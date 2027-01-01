# Android signing identity transition (2027-01-01)

The owner authorized a new permanent release signing key after the old private key was unavailable. The existing application ID remains `org.exocore.exomotion`; the official label remains ExoMotion. The authorized replacement certificate fingerprint is pinned in `packaging/android/release-cert.sha256`.

Android will not install an update over an application with the same application ID but a different signer unless a valid rotation lineage signed by the previous key exists. No such lineage is available. Export and back up all projects before removing an incompatible existing installation; do not uninstall merely to check an APK. The older `com.exomotion` identity and the separate `org.exocore.exomotion.sonicpreview` test identity are not replacements for the official app. Existing APK patches cannot be used across incompatible signing identities. Use a complete, signature-verified release from this new signing baseline.

Keep the replacement encrypted PKCS#12 keystore and its passphrase secure in the owner's approved private backup storage. Never commit either secret or attach them to ordinary release artifacts. The repository contains only the public certificate fingerprint. Official signing on the authorized signing machine must validate this exact fingerprint before packaging. Register the new public certificate with the Android developer console if required, rather than changing the package ID again.

This transition changes signing identity only; it does not publish a public release.
