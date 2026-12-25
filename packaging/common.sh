# Shared by the packaging scripts
ROOT=$(cd "$(dirname "$0")/.." && pwd)
CACHE="$ROOT/target/downloads"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n1)

# download URL NAME: fetches into the cache and checks it against SHA256SUMS
download() {
  local file="${CACHE:?}/${2:?}" want got
  mkdir -p "$CACHE"
  [ -f "$file" ] || curl -fL --retry 3 "$1" -o "$file"
  want=$(awk -v n="$2" '$2 == n { print $1 }' "$ROOT/packaging/SHA256SUMS")
  if command -v sha256sum >/dev/null; then
    got=$(sha256sum "$file")
  else
    got=$(shasum -a 256 "$file")
  fi
  if [ -z "$want" ] || [ "${got%% *}" != "$want" ]; then
    echo "Checksum mismatch for $2, delete $file and try again" >&2
    exit 1
  fi
}
