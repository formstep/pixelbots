# The phone's keys, in a real Keychain

An Xcode project in the package's folder, but not of the package: what guards these keys never
merges by itself, and nor does a change to these tests.

What's kept and deleted when is tested on the Mac, with a made-up Keychain
(`PairingsTests` in ForgePhone). These tests look at whether iOS does what that builds on: a key
made by the Secure Enclave, found again and never given away; two keys with one tag; the pairing's
item for this phone alone and only while it's unlocked; a clean start after a new install.

They run in an app with an id of its own, so the Pixelbots app's keys are out of their reach. Each
test empties this app's Keychain before and after itself. They never run on a Mac's Keychain:
`EnclaveVault` is built for iOS alone.

From the repository's root, with an existing simulator:

```sh
CARGO_BUILD_JOBS=3 bash apps/ios/scripts/build-phone.sh
bash apps/ios/scripts/test.sh keys EXISTING-UDID
```

It may not be run with `CODE_SIGNING_ALLOWED=NO`: an app without any signature has no Keychain.

Run it twice: with Face ID enrolled in the simulator (Features › Face ID › Enrolled) and without.
Each run skips one test and says so:

- **Without,** a phone is paired without an answer key, started again and installed anew.
- **With,** the pairing stops and leaves nothing behind, as the answer key can't be made.

A simulator makes no key that asks for a face, enrolled or not (`com.apple.LocalAuthentication
-1020`, iOS 27.3). So nothing about the answer key itself is shown here: only a real iPhone shows
that it's made as asked, that it asks for a face, and that it's gone once another is added.
