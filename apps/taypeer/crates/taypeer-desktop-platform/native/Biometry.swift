import Foundation
import LocalAuthentication

// Private worker protocol v1: u32 LE length (<=4096), version, opcode,
// attempt[32], binding[32], payload. No command-line or environment inputs.
// Replies echo the header with opcode|0x80, then outcome, detail, payload.
// Success: Status/Delete empty; CreateWrap generation[32], SHA256(SPKI)[32],
// ciphertext[256]; Unwrap ReadKey[32]. Only Unavailable has a nonzero detail.
// Each operation uses a fresh attempt; Cancel repeats the exact active id/binding.
// B2 computes binding from namespace, DB, working copy, root and epoch, and records
// generation before CreateWrap. Native success alone is not enrollment proof.
enum BiometryOperation: UInt8 {
    case status = 1, createWrap = 2, unwrap = 3, delete = 4, cancel = 5
}

enum BiometryFailure: UInt8, Error {
    case unavailable = 1, cancelled = 2, denied = 3, invalidated = 4
    case protocolViolation = 5, keychain = 6
}

enum BiometryUnavailable: UInt8 {
    case missingProvisioning = 1, noBiometry = 2, notEnrolled = 3, lockedOut = 4
}

struct BiometryRequest {
    let operation: BiometryOperation
    let attempt: Data
    let binding: Data
    var payload: Data

    init(frame: Data) throws {
        guard frame.count >= 66, frame.count <= 4096, frame[0] == 1,
              let operation = BiometryOperation(rawValue: frame[1]) else {
            throw BiometryFailure.protocolViolation
        }
        let size: Int
        switch operation {
        case .status, .cancel: size = 0
        case .createWrap: size = 64 // generation[32], ReadKey[32]
        case .unwrap: size = 288 // generation[32], RSA ciphertext[256]
        case .delete: size = 32 // generation[32]
        }
        guard frame.count == 66 + size else { throw BiometryFailure.protocolViolation }
        self.operation = operation
        attempt = frame.subdata(in: 2..<34)
        binding = frame.subdata(in: 34..<66)
        payload = frame.subdata(in: 66..<frame.count)
    }

    func response(_ result: Result<Data, BiometryFailure>, detail: UInt8 = 0) -> Data {
        var response = Data([1, operation.rawValue | 0x80])
        response.append(attempt)
        response.append(binding)
        switch result {
        case .success(let payload): response.append(contentsOf: [0, 0]); response.append(payload)
        case .failure(let failure): response.append(contentsOf: [failure.rawValue, detail])
        }
        return response
    }
}

// Cancellation revokes publication before invalidating a possibly blocked OS operation.
final class BiometryAttempt {
    private let lock = NSLock()
    private var cancelled = false
    private var context: LAContext?

    func authenticationContext() throws -> LAContext {
        lock.lock()
        defer { lock.unlock() }
        guard !cancelled else { throw BiometryFailure.cancelled }
        if let context { return context }
        let created = LAContext()
        created.localizedFallbackTitle = ""
        created.localizedReason = "Unlock Taypeer using Touch ID."
        context = created
        return created
    }

    func check() throws {
        lock.lock()
        defer { lock.unlock() }
        if cancelled { throw BiometryFailure.cancelled }
    }

    func cancel() {
        lock.lock()
        cancelled = true
        let owned = context
        lock.unlock()
        owned?.invalidate()
    }
}

struct BiometryOutput {
    var payload: Data
    // A newly created key is removed if the result cannot reach its worker.
    let discard: (() -> Void)?
    init(_ payload: Data = Data(), discard: (() -> Void)? = nil) {
        self.payload = payload
        self.discard = discard
    }
}

protocol BiometryProvider {
    func provisioned() -> Bool
    func biometryUnavailable() -> BiometryUnavailable?
    func execute(_ request: BiometryRequest, attempt: BiometryAttempt) throws -> BiometryOutput
}

final class BiometrySession {
    private let provider: BiometryProvider
    private let emit: (Data) throws -> Void
    private let lock = NSLock()
    private let queue = DispatchQueue(label: "app.taypeer.private-biometry")
    private let pending = DispatchGroup()
    private var active: (id: Data, binding: Data, owner: BiometryAttempt)?
    private var used = Set<Data>()
    private var closed = false

    init(provider: BiometryProvider, emit: @escaping (Data) throws -> Void) {
        self.provider = provider
        self.emit = emit
    }

    func receive(_ request: BiometryRequest) {
        lock.lock()
        defer { lock.unlock() }
        guard !closed else { return }
        if request.operation == .cancel {
            guard let current = active, current.id == request.attempt,
                  current.binding == request.binding else {
                send(request.response(.failure(.protocolViolation)))
                return
            }
            active = nil
            current.owner.cancel()
            send(request.response(.failure(.cancelled)))
            return
        }
        // Bound both replay state and the lifetime of this private process.
        guard active == nil, used.count < 4096, used.insert(request.attempt).inserted else {
            send(request.response(.failure(.protocolViolation)))
            return
        }
        let attempt = BiometryAttempt()
        active = (request.attempt, request.binding, attempt)
        pending.enter()
        queue.async { [self] in
            var request = request
            defer {
                request.payload.resetBytes(in: 0..<request.payload.count)
                pending.leave()
            }
            let result: Result<BiometryOutput, BiometryFailure>
            var detail: UInt8 = 0
            let unavailable: BiometryUnavailable?
            if !provider.provisioned() {
                unavailable = .missingProvisioning
            } else if request.operation == .delete {
                unavailable = nil
            } else {
                unavailable = provider.biometryUnavailable()
            }
            if let unavailable {
                detail = unavailable.rawValue
                result = .failure(.unavailable)
            } else {
                do {
                    try attempt.check()
                    result = .success(try provider.execute(request, attempt: attempt))
                } catch let failure as BiometryFailure {
                    result = .failure(failure)
                } catch {
                    result = .failure(.keychain)
                }
            }
            complete(request, attempt: attempt, result: result, detail: detail)
        }
    }

    func close() {
        lock.lock()
        closed = true
        let previous = active
        active = nil
        lock.unlock()
        previous?.owner.cancel()
    }

    func wait(timeout: DispatchTime = .now() + 5) -> Bool {
        pending.wait(timeout: timeout) == .success
    }

    private func complete(_ request: BiometryRequest, attempt: BiometryAttempt,
                          result: Result<BiometryOutput, BiometryFailure>, detail: UInt8) {
        lock.lock()
        guard !closed, active?.owner === attempt else {
            lock.unlock()
            if case .success(var output) = result {
                output.payload.resetBytes(in: 0..<output.payload.count)
                output.discard?()
            }
            return
        }
        active = nil
        switch result {
        case .success(var output):
            let sent = send(request.response(.success(output.payload)))
            lock.unlock()
            output.payload.resetBytes(in: 0..<output.payload.count)
            if !sent { output.discard?() }
        case .failure(let failure):
            send(request.response(.failure(failure), detail: detail))
            lock.unlock()
        }
    }

    @discardableResult private func send(_ frame: Data) -> Bool {
        do { try emit(frame); return true }
        catch {
            closed = true
            let previous = active
            active = nil
            previous?.owner.cancel()
            return false
        }
    }
}

enum BiometryFrames {
    static func read(_ input: FileHandle) throws -> Data? {
        guard let prefix = try exact(input, count: 4, allowEOF: true) else { return nil }
        let size = prefix.enumerated().reduce(UInt32(0)) { $0 | UInt32($1.element) << ($1.offset * 8) }
        guard (66...4096).contains(size), let frame = try exact(input, count: Int(size)) else {
            throw BiometryFailure.protocolViolation
        }
        return frame
    }

    static func write(_ frame: Data, to output: FileHandle) throws {
        // All replies fit one atomic pipe write; the production fd is nonblocking.
        guard frame.count <= 388 else { throw BiometryFailure.protocolViolation }
        var size = UInt32(frame.count).littleEndian
        let prefix = withUnsafeBytes(of: &size) { Data($0) }
        let envelope = prefix + frame
        let written = envelope.withUnsafeBytes { Darwin.write(output.fileDescriptor, $0.baseAddress, $0.count) }
        guard written == envelope.count else { throw BiometryFailure.cancelled }
    }

    private static func exact(_ input: FileHandle, count: Int, allowEOF: Bool = false) throws -> Data? {
        var result = Data()
        while result.count < count {
            guard let bytes = try input.read(upToCount: count - result.count), !bytes.isEmpty else {
                if allowEOF && result.isEmpty { return nil }
                throw BiometryFailure.protocolViolation
            }
            result.append(bytes)
        }
        return result
    }
}

#if !BIOMETRY_SELF_TEST
@main struct BiometryMain {
    static func main() {
        signal(SIGPIPE, SIG_IGN)
        guard fcntl(STDOUT_FILENO, F_SETFL, O_NONBLOCK) != -1 else { return }
        let session = BiometrySession(provider: NativeBiometry()) { frame in
            try BiometryFrames.write(frame, to: .standardOutput)
        }
        do {
            while var frame = try BiometryFrames.read(.standardInput) {
                defer { frame.resetBytes(in: 0..<frame.count) }
                session.receive(try BiometryRequest(frame: frame))
            }
        } catch { /* The private channel fails closed without logging input. */ }
        session.close()
        _ = session.wait()
    }
}
#endif
