// Not on a Mac, not even for its tests: there it would be your own Keychain.
#if os(iOS)
    import Foundation
    import Security

    /// This phone's Secure Enclave and Keychain. All of it is for this phone
    /// alone and only while it's unlocked, so none of it is in a backup or in
    /// iCloud.
    struct EnclaveVault: Vault {
        private static let service = "forge"

        /// What each query for the pairing says.
        private static var items: [CFString: Any] {
            [
                kSecClass: kSecClassGenericPassword,
                kSecAttrService: service,
                kSecAttrSynchronizable: false,
            ]
        }
        /// Only the Enclave's, so that no other key is taken for one.
        private static var keys: [CFString: Any] {
            [kSecClass: kSecClassKey, kSecAttrTokenID: kSecAttrTokenIDSecureEnclave]
        }

        func hasBiometry() throws -> Bool { try Biometry.isSetUp() }

        static func access(_ use: KeyUse) throws -> SecAccessControl {
            var why: Unmanaged<CFError>?
            guard
                let access = SecAccessControlCreateWithFlags(
                    nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
                    use == .answer ? [.privateKeyUsage, .biometryCurrentSet] : .privateKeyUsage,
                    &why)
            else { throw KeepError(why) }
            return access
        }

        func makeKey(_ use: KeyUse, tag: String) throws -> MadeKey {
            let wanted: [CFString: Any] = [
                kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
                kSecAttrKeySizeInBits: 256,
                kSecAttrTokenID: kSecAttrTokenIDSecureEnclave,
                kSecPrivateKeyAttrs: [
                    kSecAttrIsPermanent: true,
                    kSecAttrApplicationTag: Data(tag.utf8),
                    kSecAttrAccessControl: try Self.access(use),
                ] as [CFString: Any],
            ]
            var why: Unmanaged<CFError>?
            guard let key = SecKeyCreateRandomKey(wanted as CFDictionary, &why) else {
                throw KeepError(why)
            }
            let has = SecKeyCopyAttributes(key) as? [CFString: Any]
            guard let label = has?[kSecAttrApplicationLabel] as? Data else { throw KeepError.noKey }
            return MadeKey(
                name: KeyName(tag: tag, label: label), signer: try EnclaveSigner(key))
        }

        func keys() throws -> [KeyName] {
            try attributes(of: Self.keys).compactMap { key in
                guard let tag = key[kSecAttrApplicationTag] as? Data,
                    let label = key[kSecAttrApplicationLabel] as? Data
                else { return nil }
                return KeyName(tag: String(decoding: tag, as: UTF8.self), label: label)
            }
        }

        func signer(_ name: KeyName) throws -> (any PhoneSigner)? {
            var query = Self.query(name)
            query[kSecReturnRef] = true
            guard let found = try copy(query) else { return nil }
            guard CFGetTypeID(found) == SecKeyGetTypeID() else { throw KeepError.noKey }
            return try EnclaveSigner(found as! SecKey)
        }

        func delete(_ name: KeyName) throws { try delete(Self.query(name)) }

        func accounts() throws -> [String] {
            try attributes(of: Self.items).compactMap { $0[kSecAttrAccount] as? String }
        }

        func item(_ account: String) throws -> Data? {
            var query = Self.query(account)
            query[kSecReturnData] = true
            guard let found = try copy(query) else { return nil }
            guard let item = found as? Data else { throw KeepError.unreadable }
            return item
        }

        func put(_ item: Data, at account: String) throws {
            let query = Self.query(account)
            let new: [CFString: Any] = [
                kSecValueData: item,
                kSecAttrAccessible: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            ]
            let status = SecItemUpdate(query as CFDictionary, new as CFDictionary)
            guard status == errSecItemNotFound else { return try check(status) }
            try check(SecItemAdd(query.merging(new) { $1 } as CFDictionary, nil))
        }

        func remove(_ account: String) throws { try delete(Self.query(account)) }

        func wipe() throws {
            let items = Result { try delete(Self.items) }
            // Every key of the app, whatever made it.
            let keys = Result { try delete([kSecClass: kSecClassKey]) }
            try items.get()
            try keys.get()
        }

        private static func query(_ name: KeyName) -> [CFString: Any] {
            keys.merging([
                kSecAttrApplicationTag: Data(name.tag.utf8),
                kSecAttrApplicationLabel: name.label,
            ]) { $1 }
        }

        private static func query(_ account: String) -> [CFString: Any] {
            items.merging([kSecAttrAccount: account]) { $1 }
        }

        /// Without what's in them: a locked item is then listed too, and says
        /// that it's locked once it's read, rather than being passed over.
        private func attributes(of query: [CFString: Any]) throws -> [[CFString: Any]] {
            var query = query
            query[kSecMatchLimit] = kSecMatchLimitAll
            query[kSecReturnAttributes] = true
            guard let found = try copy(query) else { return [] }
            guard let all = found as? [[CFString: Any]] else { throw KeepError.unreadable }
            return all
        }

        private func copy(_ query: [CFString: Any]) throws -> CFTypeRef? {
            var found: CFTypeRef?
            let status = SecItemCopyMatching(query as CFDictionary, &found)
            if status == errSecItemNotFound { return nil }
            try check(status)
            return found
        }

        private func delete(_ query: [CFString: Any]) throws {
            let status = SecItemDelete(query as CFDictionary)
            if status != errSecItemNotFound { try check(status) }
        }

        private func check(_ status: OSStatus) throws {
            guard status == errSecSuccess else { throw KeepError.refused(Int(status)) }
        }
    }
#endif
