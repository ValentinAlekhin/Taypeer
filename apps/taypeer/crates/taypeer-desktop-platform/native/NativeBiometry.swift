import CryptoKit
import Foundation
import LocalAuthentication
import Security

// Software RSA protected by the Data Protection Keychain, not Secure Enclave RSA.
final class NativeBiometry: BiometryProvider {
    func biometryUnavailable() -> BiometryUnavailable? {
        let context = LAContext()
        var error: NSError?
        guard context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &error) else {
            switch error?.code {
            case LAError.biometryNotEnrolled.rawValue: return .notEnrolled
            case LAError.biometryLockout.rawValue: return .lockedOut
            default: return .noBiometry
            }
        }
        return nil
    }

    func execute(_ request: BiometryRequest, attempt: BiometryAttempt) throws -> BiometryOutput {
        if request.operation == .status { return BiometryOutput() }
        let generation = request.payload.prefix(32)
        let tag = Data("app.taypeer.biometry.v1:".utf8) + request.binding + generation
        if request.operation == .delete {
            try remove(tag)
            return BiometryOutput()
        }
        let context = try attempt.authenticationContext()
        if request.operation == .createWrap {
            return try create(request, tag: tag, context: context, attempt: attempt)
        }
        guard request.operation == .unwrap else { throw BiometryFailure.protocolViolation }
        let key = try lookup(tag, context: context)
        guard SecKeyIsAlgorithmSupported(key, .decrypt, .rsaEncryptionOAEPSHA256) else {
            throw BiometryFailure.keychain
        }
        var error: Unmanaged<CFError>?
        guard let clear = SecKeyCreateDecryptedData(key, .rsaEncryptionOAEPSHA256,
                                                   request.payload.suffix(256) as CFData, &error) else {
            throw failure(error?.takeRetainedValue())
        }
        var plaintext = clear as Data
        defer { plaintext.resetBytes(in: 0..<plaintext.count) }
        try attempt.check()
        guard plaintext.count == 32 else { throw BiometryFailure.protocolViolation }
        return BiometryOutput(plaintext)
    }

    private func create(_ request: BiometryRequest, tag: Data, context: LAContext,
                        attempt: BiometryAttempt) throws -> BiometryOutput {
        var error: Unmanaged<CFError>?
        guard let access = SecAccessControlCreateWithFlags(nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
                                                           .biometryCurrentSet, &error) else {
            throw failure(error?.takeRetainedValue())
        }
        // SecKey generation may accept duplicate tags; never create over an existing generation.
        var existing = baseQuery(tag)
        existing[kSecReturnAttributes as String] = true
        let noUI = LAContext()
        noUI.interactionNotAllowed = true
        existing[kSecUseAuthenticationContext as String] = noUI
        guard SecItemCopyMatching(existing as CFDictionary, nil) == errSecItemNotFound else {
            throw BiometryFailure.denied
        }
        let attributes: [String: Any] = [
            kSecAttrKeyType as String: kSecAttrKeyTypeRSA,
            kSecAttrKeySizeInBits as String: 2048,
            kSecUseDataProtectionKeychain as String: true,
            kSecPrivateKeyAttrs as String: [
                kSecAttrIsPermanent as String: true,
                kSecAttrApplicationTag as String: tag,
                kSecAttrSynchronizable as String: false,
                kSecAttrAccessControl as String: access,
            ],
            kSecUseAuthenticationContext as String: context,
        ]
        guard let key = SecKeyCreateRandomKey(attributes as CFDictionary, &error) else {
            throw failure(error?.takeRetainedValue())
        }
        var delivered = false
        defer { if !delivered { try? remove(tag) } }
        try attempt.check()
        guard let publicKey = SecKeyCopyPublicKey(key),
              SecKeyGetBlockSize(publicKey) == 256,
              SecKeyIsAlgorithmSupported(publicKey, .encrypt, .rsaEncryptionOAEPSHA256),
              let representation = SecKeyCopyExternalRepresentation(publicKey, &error) as Data? else {
            throw BiometryFailure.keychain
        }
        // Security exports RSA public keys as PKCS#1; this fixed prefix is DER SPKI RSA2048/F4.
        guard representation.count == 270,
              representation.prefix(9) == Data([0x30, 0x82, 1, 0x0a, 2, 0x82, 1, 1, 0]),
              representation.suffix(5) == Data([2, 3, 1, 0, 1]) else {
            throw BiometryFailure.keychain
        }
        let spki = Data([0x30, 0x82, 1, 0x22, 0x30, 0x0d, 6, 9, 0x2a, 0x86, 0x48, 0x86,
                         0xf7, 0x0d, 1, 1, 1, 5, 0, 3, 0x82, 1, 0x0f, 0]) + representation
        var clear = Data(request.payload.suffix(32))
        defer { clear.resetBytes(in: 0..<clear.count) }
        guard let wrapped = SecKeyCreateEncryptedData(publicKey, .rsaEncryptionOAEPSHA256,
                                                      clear as CFData, &error) as Data?,
              wrapped.count == 256 else { throw failure(error?.takeRetainedValue()) }
        try attempt.check()
        let output = request.payload.prefix(32) + Data(SHA256.hash(data: spki)) + wrapped
        delivered = true
        return BiometryOutput(output, discard: { [self] in try? remove(tag) })
    }

    private func lookup(_ tag: Data, context: LAContext) throws -> SecKey {
        var query = baseQuery(tag)
        query[kSecReturnRef as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitAll
        query[kSecUseAuthenticationContext as String] = context
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        guard status == errSecSuccess else { throw failure(status) }
        guard let keys = result as? [SecKey], keys.count == 1 else { throw BiometryFailure.keychain }
        return keys[0]
    }

    private func remove(_ tag: Data) throws {
        var query = baseQuery(tag)
        let context = LAContext()
        context.interactionNotAllowed = true
        query[kSecUseAuthenticationContext as String] = context
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw failure(status) }
    }

    private func baseQuery(_ tag: Data) -> [String: Any] {
        [kSecClass as String: kSecClassKey, kSecAttrKeyType as String: kSecAttrKeyTypeRSA,
         kSecAttrKeyClass as String: kSecAttrKeyClassPrivate, kSecAttrApplicationTag as String: tag,
         kSecUseDataProtectionKeychain as String: true, kSecAttrSynchronizable as String: false]
    }

    private func failure(_ error: CFError?) -> BiometryFailure {
        guard let error else { return .keychain }
        if CFErrorGetDomain(error) == LAError.errorDomain as CFString {
            switch CFErrorGetCode(error) {
            case LAError.userCancel.rawValue, LAError.appCancel.rawValue, LAError.systemCancel.rawValue:
                return .cancelled
            case LAError.authenticationFailed.rawValue, LAError.userFallback.rawValue: return .denied
            default: return .keychain
            }
        }
        return failure(OSStatus(CFErrorGetCode(error)))
    }

    private func failure(_ status: OSStatus) -> BiometryFailure {
        switch status {
        case errSecUserCanceled: return .cancelled
        case errSecAuthFailed, errSecInteractionNotAllowed: return .denied
        case errSecItemNotFound: return .invalidated
        default: return .keychain
        }
    }

    func provisioned() -> Bool {
        // Packaging must explicitly enable this only after native provisioned-bundle acceptance.
        // The flag alone never authorizes Keychain access.
        #if TAYPEER_PROVISIONED_BIOMETRY
        let bundle = Bundle.main
        guard bundle.bundleURL.pathExtension == "app",
              FileManager.default.fileExists(atPath: bundle.bundleURL.appendingPathComponent(
                "Contents/embedded.provisionprofile").path),
              let task = SecTaskCreateFromSelf(nil),
              let app = SecTaskCopyValueForEntitlement(task, "com.apple.application-identifier" as CFString, nil) as? String,
              let team = SecTaskCopyValueForEntitlement(task, "com.apple.developer.team-identifier" as CFString, nil) as? String,
              let groups = SecTaskCopyValueForEntitlement(task, "keychain-access-groups" as CFString, nil) as? [String],
              !team.isEmpty, app.hasPrefix(team + "."), groups.contains(app) else { return false }
        var code: SecCode?
        var staticCode: SecStaticCode?
        var requirement: SecRequirement?
        guard SecCodeCopySelf([], &code) == errSecSuccess, let code,
              SecRequirementCreateWithString("anchor apple generic" as CFString, [], &requirement) == errSecSuccess,
              let requirement, SecCodeCheckValidity(code, [], requirement) == errSecSuccess,
              SecCodeCopyStaticCode(code, [], &staticCode) == errSecSuccess, let staticCode,
              SecStaticCodeCheckValidity(staticCode, SecCSFlags(rawValue: kSecCSStrictValidate),
                                        requirement) == errSecSuccess else { return false }
        return true
        #else
        return false
        #endif
    }
}
