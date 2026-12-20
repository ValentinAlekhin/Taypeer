"""Single local Droplet lease. The caller verifies cloud state through MCP."""

from datetime import datetime, timedelta, timezone
import fcntl
import json
import os
import re
import secrets
import tempfile

from .runner import TaskError


def now():
    return datetime.now(timezone.utc).replace(microsecond=0)


def read_record(path):
    try:
        record = json.loads(path.read_text(encoding="utf-8"))
        fields = {"run_id", "droplet_id", "started_at", "deadline", "cleanup_pending"}
        if not isinstance(record, dict) or set(record) != fields or type(record["cleanup_pending"]) is not bool:
            raise ValueError
        if not re.fullmatch("[0-9a-f]{24}", record["run_id"]):
            raise ValueError
        server = record["droplet_id"]
        if server is not None and (type(server) is not int or server <= 0):
            raise ValueError
        start, end = (datetime.fromisoformat(record[key]) for key in ("started_at", "deadline"))
        if start.tzinfo != timezone.utc or end.tzinfo != timezone.utc or not 0 < (end - start).total_seconds() <= 3600:
            raise ValueError
        return record
    except FileNotFoundError:
        return None
    except (ValueError, TypeError, RecursionError):
        raise TaskError("Invalid Droplet journal / Повреждён журнал VPS") from None


def save(path, record):
    with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, delete=False) as stream:
        try:
            json.dump(record, stream)
            stream.flush()
            os.fsync(stream.fileno())
            os.replace(stream.name, path)
        except BaseException:
            os.unlink(stream.name)
            raise


def update(path, args, current):
    record = read_record(path)
    if args.action == "status":
        return record
    if args.action == "begin":
        if record:
            raise TaskError("Unclosed run / Предыдущий запуск не закрыт")
        record = dict(run_id=secrets.token_hex(12), droplet_id=None, cleanup_pending=False, started_at=current.isoformat(),
                      deadline=(current + timedelta(minutes=args.minutes)).isoformat())
    else:
        if not record or record["run_id"] != args.run_id:
            raise TaskError("Run mismatch / Запуск не найден или сменился")
        if args.action == "bind":
            if record["droplet_id"] not in (None, args.id):
                raise TaskError("Already bound to another ID / Сохранён другой ID")
            record["droplet_id"] = args.id
        elif args.pending:
            record["cleanup_pending"] = True
        else:
            if record["droplet_id"] != args.absent:
                raise TaskError("Absence not confirmed for this ID / Отсутствие этого ID не подтверждено")
            path.unlink()
            return None
    save(path, record)
    return record


def run(runner, args):
    if args.action == "begin" and not 1 <= args.minutes <= 60:
        raise TaskError("Expected 1–60 minutes / Укажи от 1 до 60 минут")
    if args.action == "bind" and args.id <= 0:
        raise TaskError("Expected positive ID / Нужен положительный ID")
    if runner.dry_run:
        runner.note(f"Local journal / Локальный журнал VPS: {args.action}")
        return

    directory = runner.root / "local-data/droplets"
    path = directory / "active.json"
    if any(item.is_symlink() for item in (directory.parent, directory, path)):
        raise TaskError("Refusing journal symlink / Символическая ссылка в пути журнала VPS")
    if args.action == "begin":
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    elif args.action == "status" and not directory.exists():
        runner.note("{}")
        return

    # Lock the stable directory inode across replacement and removal of active.json.
    fd = os.open(directory, os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        current = now()
        record = update(path, args, current)
        if args.action != "status":
            os.fsync(fd)
    finally:
        os.close(fd)
    if record:
        remaining = datetime.fromisoformat(record["deadline"]) - current
        record.update(name="taypeer-qa-" + record["run_id"], remaining_seconds=max(0, int(remaining.total_seconds())))
    runner.note(json.dumps(record or {}))
