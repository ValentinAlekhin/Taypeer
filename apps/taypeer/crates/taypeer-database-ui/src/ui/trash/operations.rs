//! Read-only trash projections and immutable, disjoint lifecycle requests.
use crate::backend::{Connection, Ticket};
use serde::de::DeserializeOwned;
use std::collections::BTreeSet;
use taypeer_core::{GroupId, GroupRef, OperationId};
use taypeer_runtime::{Command, RuntimeError, Worker};
use taypeer_services::{
    GroupNode, InspectionTarget, InspectionView, LifecycleAction, ObjectAddress, ObjectId,
    ObjectStatus, PreparedLifecycle, TreeView,
};

#[derive(Clone)]
pub(super) struct Row {
    pub address: ObjectAddress,
    pub name: String,
    pub parent: String,
    pub parent_id: Option<GroupId>,
    pub conflicted: bool,
}
#[derive(Clone)]
pub(super) struct Destination {
    pub group: Option<GroupRef>,
    pub label: String,
}
pub(super) struct Snapshot {
    pub rows: Vec<Row>,
    pub destinations: Vec<Destination>,
}
pub(super) struct Request {
    pub prepared: PreparedLifecycle,
    pub operation: OperationId,
}
pub(super) struct Batch {
    pub requests: Vec<Request>,
    pub completed: usize,
    pub groups: usize,
    pub entries: usize,
    pub action: LifecycleAction,
}
impl Batch {
    pub fn send(&self, connection: &Connection) -> Ticket<Vec<ObjectId>> {
        let request = &self.requests[self.completed];
        connection.command(Command::ConfirmLifecycle {
            prepared: request.prepared.clone(),
            operation: request.operation.clone(),
        })
    }
}
fn read<T: DeserializeOwned>(worker: &mut Worker, mut command: Command) -> Result<T, RuntimeError> {
    let result = worker.request(&command);
    command.erase_input();
    serde_json::from_value(result?).map_err(|_| RuntimeError::Protocol)
}
fn changed() -> RuntimeError {
    taypeer_services::ServiceError::Conflict.into()
}
fn check_selection(
    prepared: &PreparedLifecycle,
    address: &ObjectAddress,
    destination: &Option<GroupRef>,
) -> Result<(), RuntimeError> {
    let mut roots = prepared
        .affected
        .keys()
        .filter(|candidate| candidate.object == address.object);
    if roots.next() != Some(address)
        || roots.next().is_some()
        || &prepared.destination != destination
    {
        return Err(changed());
    }
    Ok(())
}
fn group_path(group: Option<&GroupId>, groups: &[GroupNode], database_name: &str) -> String {
    let mut cursor = group.cloned();
    let mut visited = BTreeSet::new();
    let mut names = Vec::new();
    while let Some(id) = cursor {
        if !visited.insert(id.clone()) {
            break;
        }
        let Some(group) = groups
            .iter()
            .find(|node| node.address.object == ObjectId::Group(id.clone()) && node.current)
        else {
            break;
        };
        names.push(group.name.clone());
        cursor = group
            .placement
            .parent
            .as_ref()
            .map(|parent| parent.id.clone());
    }
    names.reverse();
    if names.is_empty() {
        if group.is_none() {
            database_name.into()
        } else {
            "—".into()
        }
    } else {
        names.join(" / ")
    }
}
pub(super) fn load(connection: &Connection, database_name: String) -> Ticket<Snapshot> {
    connection.run(move |worker| {
        let tree: TreeView = read(worker, Command::Tree)?;
        let mut rows = Vec::new();
        for state in tree
            .objects
            .iter()
            .filter(|state| state.status == ObjectStatus::Trashed)
        {
            let (name, parent_id) = match &state.address.object {
                ObjectId::Group(_) => {
                    let group = tree
                        .groups
                        .iter()
                        .find(|group| group.address == state.address)
                        .ok_or(RuntimeError::Protocol)?;
                    (
                        group.name.clone(),
                        group
                            .placement
                            .parent
                            .as_ref()
                            .map(|parent| parent.id.clone()),
                    )
                }
                ObjectId::Entry(_) => {
                    let view: InspectionView = read(
                        worker,
                        Command::Inspect(InspectionTarget::Object(state.address.clone())),
                    )?;
                    let InspectionView::Entry { heads, entry, .. } = view else {
                        return Err(RuntimeError::Protocol);
                    };
                    if heads != tree.heads {
                        return Err(changed());
                    }
                    (entry.title, Some(entry.group_id))
                }
            };
            rows.push(Row {
                address: state.address.clone(),
                parent: group_path(parent_id.as_ref(), &tree.groups, &database_name),
                parent_id,
                name,
                conflicted: state.conflicted,
            });
        }
        rows.sort_by(|left, right| {
            left.name
                .cmp(&right.name)
                .then(left.address.cmp(&right.address))
        });
        let destinations = tree
            .groups
            .iter()
            .filter(|group| {
                group.status == ObjectStatus::Active && group.current && !group.placement_conflict
            })
            .filter_map(|group| match &group.address.object {
                ObjectId::Group(id) => Some(Destination {
                    group: Some(GroupRef {
                        id: id.clone(),
                        generation: group.address.generation.clone(),
                    }),
                    label: group_path(Some(id), &tree.groups, &database_name),
                }),
                ObjectId::Entry(_) => None,
            })
            .collect();
        Ok(Snapshot { rows, destinations })
    })
}
pub(super) fn prepare(
    connection: &Connection,
    action: LifecycleAction,
    targets: Vec<ObjectAddress>,
    destination: Option<GroupRef>,
) -> Ticket<Batch> {
    connection.run(move |worker| {
        let mut selections = Vec::<PreparedLifecycle>::new();
        for address in targets {
            let prepared: PreparedLifecycle = read(
                worker,
                Command::PrepareLifecycle {
                    action,
                    target: address.object.clone(),
                    destination: destination.as_ref().map(|group| group.id.clone()),
                },
            )?;
            // The protocol takes IDs; review only the captured target and destination lifetimes.
            check_selection(&prepared, &address, &destination)?;
            if selections
                .first()
                .is_some_and(|first| first.heads != prepared.heads)
            {
                return Err(changed());
            }
            selections.push(prepared);
        }
        selections.sort_by_key(|selection| std::cmp::Reverse(selection.affected.len()));
        let mut covered = BTreeSet::new();
        let mut requests = Vec::new();
        for prepared in selections {
            let addresses: BTreeSet<_> = prepared.affected.keys().cloned().collect();
            if addresses.is_subset(&covered) {
                continue;
            }
            if !addresses.is_disjoint(&covered) {
                return Err(taypeer_services::ServiceError::Conflict.into());
            }
            covered.extend(addresses);
            requests.push(Request {
                prepared,
                operation: taypeer_services::new_operation_id()?,
            });
        }
        if requests.is_empty() {
            return Err(taypeer_services::ServiceError::NotFound.into());
        }
        let groups = covered
            .iter()
            .filter(|address| matches!(address.object, ObjectId::Group(_)))
            .count();
        let entries = covered.len() - groups;
        Ok(Batch {
            requests,
            completed: 0,
            groups,
            entries,
            action,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use taypeer_core::{DatabaseId, GenerationId};

    #[test]
    fn review_rejects_a_replaced_restore_destination() {
        let address = ObjectAddress {
            object: ObjectId::Group(GroupId::new("PUBLIC trashed group")),
            generation: GenerationId::new("PUBLIC retained lifetime"),
        };
        let destination = GroupRef {
            id: GroupId::new("PUBLIC active destination"),
            generation: GenerationId::new("PUBLIC selected lifetime"),
        };
        let mut prepared = PreparedLifecycle {
            database: DatabaseId::new("PUBLIC database"),
            heads: vec!["PUBLIC head".into()],
            action: LifecycleAction::Restore,
            target: address.object.clone(),
            destination: Some(destination.clone()),
            affected: BTreeMap::from([(address.clone(), BTreeSet::new())]),
        };
        let captured = Some(destination);
        assert!(check_selection(&prepared, &address, &captured).is_ok());

        // Recovery can retain the GroupId while replacing its lifetime before Prepare.
        prepared.destination.as_mut().unwrap().generation =
            GenerationId::new("PUBLIC recovered lifetime");
        assert!(check_selection(&prepared, &address, &captured).is_err());
        assert!(check_selection(&prepared, &address, &None).is_err());

        prepared.destination = None;
        assert!(check_selection(&prepared, &address, &captured).is_err());
        assert!(check_selection(&prepared, &address, &None).is_ok());
    }
}
