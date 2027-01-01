# Test-only helpers. Never give the production installer a trust override.
# Generate an ephemeral Ed25519 key in the private fixture directory, then
# make a separate installer copy whose hardcoded public key is this fixture's.
fixture_signer() {
  fixture_dir=$1
  fixture_install="$fixture_dir/fixture-install.sh"
  # minisign 2.x defaults to a newer key type; releases use Ed25519.
  if minisign -h 2>&1 | grep -q 'use an Ed25519 key'; then fixture_ed=-E; else fixture_ed=; fi
  minisign -G $fixture_ed -W -s "$fixture_dir/fixture.key" -p "$fixture_dir/fixture.pub" >/dev/null
  fixture_pub=$(tail -n 1 "$fixture_dir/fixture.pub")
  real_pub='RWSDk5EwwaixrUQu9MK9dROF9fgaROspv2Fa6HGOtxM9iSYk4uAed7wM'
  [ -n "$fixture_pub" ] && [ "$fixture_pub" != "$real_pub" ] || fail "cannot create fixture key"
  sed "s|$real_pub|$fixture_pub|g" blood/install.sh > "$fixture_install"
  grep -Fq "$fixture_pub" "$fixture_install" || fail "fixture installer key missing"
  if grep -Fq "$real_pub" "$fixture_install"; then fail "fixture installer retained public release trust"; fi
}
fixture_sign_manifest() {
  manifest_file=$1
  minisign -S -m "$manifest_file" -s "$fixture_dir/fixture.key" -x "$manifest_file.minisig" >/dev/null
  base64 < "$manifest_file.minisig" | tr -d '\r\n' > "$manifest_file.sig"
  rm -f "$manifest_file.minisig"
}
