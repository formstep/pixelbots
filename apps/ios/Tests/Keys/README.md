# The phone's keys, in a real Keychain

What's kept and deleted when is tested on the Mac, with a made-up Keychain
(`PairingsTests` in ForgePhone). These tests look at whether iOS does what that builds on: a key
made by the Secure Enclave, found again and never given away; two keys with one tag; the pairing's
item for this phone alone and only while it's unlocked; a clean start after a new install.

They run in an app with an id of its own, so the Forge app's keys are out of their reach. Each
test empties this app's Keychain before and after itself. They never run on a Mac's Keychain:
`EnclaveVault` is built for iOS alone.

From the repository's root, with an existing simulator:

```sh
CARGO_BUILD_JOBS=3 bash apps/ios/scripts/build-phone.sh
bash apps/ios/scripts/test.sh keys EXISTING-UDID
```

It may not be run with `CODE_SIGNING_ALLOWED=NO`: an app without any signature has no Keychain.

With Face ID enrolled in the simulator (Features › Face ID › Enrolled) the answer key is made and
looked at; without, it's checked that there's none. No test signs with it. Only a real iPhone shows
that it asks for a face, and that it's gone once another is added.
