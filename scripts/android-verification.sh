#!/usr/bin/env bash
# Check the public GitHub downloads, or prepare a private Android ownership APK.
set +x
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
source scripts/android-names.sh
die() { echo "Error: $*" >&2; exit 1; }
[[ $# == 0 || ( $# == 1 && $1 == --proof ) ]] ||
    die "Usage: bash scripts/android-verification.sh [--proof]"
setup=false
source scripts/android-tools.sh
tools="$ANDROID_HOME/build-tools/${ANDROID_BUILD_TOOLS:-35.0.0}"
signer=("$tools/apksigner" -J-enable-native-access=ALL-UNNAMED)
package=org.exocore.exomotion
pin=$(<packaging/android/release-cert.sha256)
[[ $pin =~ ^[0-9a-f]{64}$ ]] || die "Invalid release certificate fingerprint."
out=target/dist/android-verification
mkdir -p "$out"
tmp=$(mktemp -d "$out/.check.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT

certificate() {
    local info
    info=$("${signer[@]}" verify --verbose --print-certs "$1") || return 1
    grep -Fxq 'Number of signers: 1' <<<"$info" || return 1
    grep -Fxq 'Verified using v3 scheme (APK Signature Scheme v3): true' <<<"$info" || return 1
    sed -n 's/^Signer #1 certificate SHA-256 digest: //p' <<<"$info"
}

if [[ ${1:-} == --proof ]]; then
    # A separate, non-launchable APK. Never put a challenge in the editor or
    # in the top level of target/dist where the GitHub publisher looks.
    key="$HOME/.local/share/ExoMotion/signing/release.p12"
    pass="$HOME/.config/ExoMotion/release.pass"
    keytool -exportcert -keystore "$key" -storepass:file "$pass" -alias exomotion |
        sha256sum | cut -d' ' -f1 | cmp - packaging/android/release-cert.sha256 ||
        die "Restore the original release credentials."
    echo "Package $package   Certificate SHA-256 $pin"
    echo "Only paste a snippet from your own Android developer account for this package." >&2
    IFS= read -rs -p "Google ownership snippet (hidden): " snippet || [[ -n ${snippet:-} ]] || die "Missing snippet."
    echo >&2
    [[ $snippet =~ ^[A-Za-z0-9_+=./-]{1,4096}$ ]] || die "Expected a single Google ownership snippet."
    mkdir "$tmp/assets"
    printf %s "$snippet" > "$tmp/assets/adi-registration.properties"
    unset snippet
    cat > "$tmp/AndroidManifest.xml" <<EOF
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="$package" android:versionCode="1" android:versionName="ownership">
    <uses-sdk android:minSdkVersion="28" android:targetSdkVersion="35"/>
    <application android:hasCode="false" android:allowBackup="false"/>
</manifest>
EOF
    "$tools/aapt2" link -I "$ANDROID_HOME/platforms/android-35/android.jar" \
        --manifest "$tmp/AndroidManifest.xml" -A "$tmp/assets" -o "$tmp/base.apk"
    "$tools/zipalign" -f 4 "$tmp/base.apk" "$tmp/aligned.apk"
    apk="$tmp/proof.apk"
    "${signer[@]}" sign --ks "$key" --ks-key-alias exomotion --ks-pass "file:$pass" \
        --out "$apk" "$tmp/aligned.apk"
    [[ $(certificate "$apk") == "$pin" ]] || die "Ownership signature failed verification."
    info=$("$tools/aapt2" dump badging "$apk")
    [[ $info == *"package: name='$package'"* && $info != *application-debuggable* ]] || die "Invalid proof manifest."
    unzip -p "$apk" assets/adi-registration.properties | cmp - "$tmp/assets/adi-registration.properties"
    mv -T "$apk" "$out/ownership-only.apk"
    echo "Upload $out/ownership-only.apk only in your Google ownership challenge. Do not distribute it."
    exit 0
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "Invalid app version."
repo=Exocore-Organization/ExoMotion
curl -q -fsS --retry 2 --max-time 45 "https://api.github.com/repos/$repo/releases/tags/v$version" > "$tmp/release.json"
jq -e --arg tag "v$version" '.tag_name == $tag and .draft == false' "$tmp/release.json" >/dev/null
report="$out/v$version.txt"
{
    echo "ExoMotion v$version   https://github.com/$repo/releases/tag/v$version"
    echo "GitHub file digests and APK signatures only. Google Play Protect makes its own scan decisions."
    for kind in release debug; do
        id=$package
        expected=$version
        if [[ $kind == debug ]]; then id=$package.debug; expected+=-debug; fi
        echo
        echo "$kind   $id"
        fingerprint=
        for arch in arm64 armv7 x86 x86_64; do
            name=ExoMotion-$(apk_label "$arch")-$kind.apk
            apk=target/dist/$name
            # Previously published tags still use the toolchain architecture names.
            legacy=ExoMotion-$arch-$kind.apk
            if [[ ! -e "$apk" ]]; then apk=target/dist/$legacy; fi
            if ! jq -e --arg file "$name" 'any(.assets[]; .name == $file)' "$tmp/release.json" >/dev/null; then
                name=$legacy
            fi
            digest=$(sha256sum "$apk" | cut -d' ' -f1)
            jq -e --arg file "$name" --arg digest "sha256:$digest" \
                'any(.assets[]; .name == $file and .state == "uploaded" and .digest == $digest)' \
                "$tmp/release.json" >/dev/null || die "GitHub digest mismatch for $name."
            cert=$(certificate "$apk") || die "Invalid signature for $name."
            [[ $cert =~ ^[0-9a-f]{64}$ ]] || die "Missing signer for $name."
            if [[ $kind == release ]]; then
                [[ $cert == "$pin" ]] || die "Unexpected release signer for $name."
            else
                [[ $cert != "$pin" ]] || die "Release key used for debug package."
            fi
            info=$("$tools/aapt2" dump badging "$apk")
            [[ $info == *"package: name='$id'"* && $info == *"versionName='$expected'"* ]] ||
                die "Package or version mismatch for $name."
            if [[ $kind == release && $info == *application-debuggable* ]]; then die "Debuggable $name."; fi
            if [[ -z $fingerprint ]]; then
                fingerprint=$cert
                echo "Signing certificate SHA-256   $cert"
                echo "File SHA-256 per APK"
            fi
            [[ $cert == "$fingerprint" ]] || die "Mixed signers for $kind."
            echo "$digest  $name"
        done
    done
} > "$tmp/report"
mv -T "$tmp/report" "$report"
cat "$report"
echo "Report saved to $report"
