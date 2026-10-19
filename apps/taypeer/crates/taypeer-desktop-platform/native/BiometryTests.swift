#if BIOMETRY_SELF_TEST
import Foundation

// This entry point is compiled separately. It has no switch in the production helper.
// PUBLIC provider data exercises the channel; NativeBiometry is never instantiated.
private final class PublicProvider: BiometryProvider {
    let started = DispatchSemaphore(value: 0)
    let release = DispatchSemaphore(value: 0)
    let discarded = DispatchSemaphore(value: 0)
    var hasProvisioning = true
    var unavailableReason: BiometryUnavailable?
    var blocking = false
    private(set) var calls = 0
    private(set) var availabilityChecks = 0

    func provisioned() -> Bool { hasProvisioning }
    func biometryUnavailable() -> BiometryUnavailable? {
        availabilityChecks += 1
        return unavailableReason
    }
    func execute(_ request: BiometryRequest, attempt: BiometryAttempt) throws -> BiometryOutput {
        calls += 1
        started.signal()
        if blocking { precondition(release.wait(timeout: .now() + 5) == .success) }
        // Deliberately ignore cancellation to model a late OS callback.
        let size = request.operation == .unwrap ? 32 : request.operation == .createWrap ? 320 : 0
        return BiometryOutput(Data(repeating: 0x50, count: size),
                              discard: { self.discarded.signal() })
    }
}

private final class Responses {
    private let lock = NSLock()
    private var frames: [Data] = []
    func append(_ frame: Data) { lock.lock(); frames.append(frame); lock.unlock() }
    func all() -> [Data] { lock.lock(); defer { lock.unlock() }; return frames }
}

@main private struct BiometryTests {
    static func frame(_ op: BiometryOperation, id: UInt8 = 1, binding: UInt8 = 2,
                      payload: Data = Data()) -> Data {
        Data([1, op.rawValue]) + Data(repeating: id, count: 32)
            + Data(repeating: binding, count: 32) + payload
    }

    static func request(_ op: BiometryOperation, id: UInt8 = 1, binding: UInt8 = 2) -> BiometryRequest {
        let size: Int
        switch op {
        case .createWrap: size = 64
        case .unwrap: size = 288
        case .delete: size = 32
        default: size = 0
        }
        return try! BiometryRequest(frame: frame(op, id: id, binding: binding,
                                               payload: Data(repeating: 0x50, count: size)))
    }

    static func rejects(_ frame: Data) {
        do { _ = try BiometryRequest(frame: frame); preconditionFailure("accepted malformed PUBLIC frame") }
        catch BiometryFailure.protocolViolation { }
        catch { preconditionFailure("unexpected parser error") }
    }

    static func main() throws {
        for op in [BiometryOperation.status, .createWrap, .unwrap, .delete, .cancel] {
            let valid = request(op)
            precondition(valid.attempt.count == 32 && valid.binding.count == 32)
            rejects(frame(op, payload: Data(repeating: 0x50, count: valid.payload.count + 1)))
            rejects(Data(frame(op).dropLast()))
        }
        rejects(Data([2, 1]) + Data(repeating: 0, count: 64))
        rejects(Data([1, 0xff]) + Data(repeating: 0, count: 64))
        rejects(Data(repeating: 0, count: 4097))

        let pipe = Pipe()
        let original = frame(.status)
        try BiometryFrames.write(original, to: pipe.fileHandleForWriting)
        try pipe.fileHandleForWriting.close()
        let decoded = try BiometryFrames.read(pipe.fileHandleForReading)
        let eof = try BiometryFrames.read(pipe.fileHandleForReading)
        precondition(decoded == original && eof == nil)
        let partial = Pipe()
        try partial.fileHandleForWriting.write(contentsOf: Data([66, 0, 0]))
        try partial.fileHandleForWriting.close()
        do { _ = try BiometryFrames.read(partial.fileHandleForReading); preconditionFailure("partial prefix") }
        catch BiometryFailure.protocolViolation { }

        let unavailable = PublicProvider()
        unavailable.hasProvisioning = false
        let refused = Responses()
        let gate = BiometrySession(provider: unavailable, emit: refused.append)
        gate.receive(request(.createWrap))
        precondition(gate.wait())
        let failure = refused.all()[0]
        precondition(failure == request(.createWrap).response(.failure(.unavailable),
                                                             detail: BiometryUnavailable.missingProvisioning.rawValue))
        precondition(unavailable.calls == 0)
        gate.receive(request(.delete, id: 2))
        precondition(gate.wait())
        precondition(refused.all().last == request(.delete, id: 2).response(.failure(.unavailable),
                                                    detail: BiometryUnavailable.missingProvisioning.rawValue))
        precondition(unavailable.calls == 0 && unavailable.availabilityChecks == 0)

        for reason in [BiometryUnavailable.noBiometry, .notEnrolled, .lockedOut] {
            let absentBiometry = PublicProvider()
            absentBiometry.unavailableReason = reason
            let replies = Responses()
            let cleanup = BiometrySession(provider: absentBiometry, emit: replies.append)
            cleanup.receive(request(.status))
            precondition(cleanup.wait())
            precondition(replies.all().last == request(.status).response(.failure(.unavailable), detail: reason.rawValue))
            cleanup.receive(request(.delete, id: 2))
            precondition(cleanup.wait())
            precondition(replies.all().last == request(.delete, id: 2).response(.success(Data())))
            precondition(absentBiometry.calls == 1 && absentBiometry.availabilityChecks == 1)
        }

        let provider = PublicProvider()
        let responses = Responses()
        let session = BiometrySession(provider: provider, emit: responses.append)
        session.receive(request(.unwrap))
        precondition(session.wait())
        precondition(responses.all()[0] == request(.unwrap).response(.success(Data(repeating: 0x50, count: 32))))
        session.receive(request(.unwrap))
        precondition(responses.all().last == request(.unwrap).response(.failure(.protocolViolation)))
        precondition(provider.calls == 1)

        for close in [false, true] {
            let blocked = PublicProvider()
            blocked.blocking = true
            let sink = Responses()
            let pending = BiometrySession(provider: blocked, emit: sink.append)
            pending.receive(request(.createWrap))
            precondition(blocked.started.wait(timeout: .now() + 5) == .success)
            if close {
                pending.close()
            } else {
                pending.receive(request(.cancel, binding: 3))
                precondition(sink.all().last == request(.cancel, binding: 3).response(.failure(.protocolViolation)))
                pending.receive(request(.cancel))
                precondition(sink.all().last == request(.cancel).response(.failure(.cancelled)))
            }
            let before = sink.all().count
            blocked.release.signal()
            precondition(pending.wait())
            precondition(sink.all().count == before)
            precondition(blocked.discarded.wait(timeout: .now() + 5) == .success)
        }

        let lost = PublicProvider()
        let broken = BiometrySession(provider: lost) { _ in throw BiometryFailure.cancelled }
        broken.receive(request(.createWrap))
        precondition(broken.wait())
        precondition(lost.discarded.wait(timeout: .now() + 5) == .success)
        broken.receive(request(.createWrap, id: 3))
        precondition(lost.calls == 1)
        print("PUBLIC biometry protocol/provider selftests passed; no native keys or authentication requested")
    }
}
#endif
