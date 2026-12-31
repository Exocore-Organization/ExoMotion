# Android install identity migration (v1.1.9)

The official release application ID changes from `com.exomotion` to
`org.exocore.exomotion`. The debug application ID similarly changes from
`com.exomotion.debug` to `org.exocore.exomotion.debug`. The established public
release certificate stays the same. The internal Java/JNI implementation namespace
remains `com.exomotion`; it is not the install identity.

This change is a **fresh installation, not an in-place update**. Android treats
the old and new application IDs as separate apps; their app-owned storage,
permissions and key stores are isolated. Do not uninstall or clear the old app
until the user's work has been checked in the new one.

## Move existing work

1. In the old ExoMotion, save your edits and export each editable project as a
   Project ZIP to a user-accessible folder, including source media. Keep a copy
   outside both app-private directories.
2. Export custom effects using the Effect Studio package export and keep their
   editable source. Export any separately stored source art or models needed
   by your projects. Record which downloaded template packs you use.
3. Install the full release APK for the new ID, using the official matching ABI.
   Keep the old app installed. Grant the new app its own required permissions.
4. Import Project ZIPs and custom effect packages; download the selected full
   template packs again. Open each important project and check layers, media,
   fonts, effects and animations. Saved voice provider API settings and other
   app-private preferences do not move automatically; reconfigure them securely.
5. Only after validating backups and imported work should you choose whether to
   remove the old application. The app never automatically deletes the old data.

No root, shared UID, permission workaround, or automatic cross-package private
file copying is used. Cross-package APK deltas are intentionally skipped; new
releases can offer deltas again from exact signed APKs with the new ID, while
desktop deltas remain independent of the Android ID.

For the new ID, register `org.exocore.exomotion` with the established signing
certificate fingerprint in Android Developer Console. Registration does not
replace signing or guarantee an install is allowed on all devices: limited
distribution accounts require authorized devices. Consult Google's current
registration instructions.
