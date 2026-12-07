#!/bin/sh
# crust installer for Alpine Linux (Raspberry Pi): static binary + OpenRC service.
#
#   wget -qO- https://famaridon.github.io/crust/install.sh | sh
#
# Pre-fill the configuration of a first install (all optional):
#
#   wget -qO- https://famaridon.github.io/crust/install.sh \
#     | OVEN_HOST=192.168.2.11 OVEN_MAC=F0:FE:6B:xx:xx:xx MQTT_HOST=192.168.1.23 sh
#
# Re-running the script upgrades the binary and keeps /etc/conf.d/crust.
#
# Installer variables:
#   CRUST_VERSION   release tag to install (default: latest release)
#   CRUST_NO_START  set to 1 to install without starting the service
#
# Configuration variables written to a NEW /etc/conf.d/crust when set:
#   OVEN_HOST OVEN_MAC ENCRYPT_KEY MQTT_HOST MQTT_PORT MQTT_USERNAME MQTT_PASSWORD
#   MQTT_BASE DEVICE_ID

set -eu

REPO="famaridon/crust"
VERSION="${CRUST_VERSION:-latest}"
BIN_PATH="/usr/local/bin/crust"
INITD="/etc/init.d/crust"
CONFD="/etc/conf.d/crust"
CONF_VARS="OVEN_HOST OVEN_MAC ENCRYPT_KEY MQTT_HOST MQTT_PORT MQTT_USERNAME MQTT_PASSWORD MQTT_BASE DEVICE_ID"

say() { printf '\033[1;33m==>\033[0m %s\n' "$*"; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

fetch() { # fetch <url> <dest>
	if command -v curl >/dev/null 2>&1; then
		curl -fsSL -o "$2" "$1"
	else
		wget -q -O "$2" "$1"
	fi
}

# --- Preconditions -----------------------------------------------------------

[ "$(id -u)" -eq 0 ] || die "run as root"
command -v openrc-run >/dev/null 2>&1 || die "OpenRC not found: this installer targets Alpine Linux"
command -v curl >/dev/null 2>&1 || command -v wget >/dev/null 2>&1 || die "curl or wget is required"

case "$(uname -m)" in
	armv7l | armv8l) TARGET="armv7-unknown-linux-musleabihf" ;;
	aarch64 | arm64) TARGET="aarch64-unknown-linux-musl" ;;
	*) die "unsupported architecture $(uname -m) (supported: armv7, aarch64)" ;;
esac

if [ "$VERSION" = "latest" ]; then
	BASE_URL="https://github.com/$REPO/releases/latest/download"
	RAW_REF="main"
else
	BASE_URL="https://github.com/$REPO/releases/download/$VERSION"
	RAW_REF="$VERSION"
fi
BASE_URL="${CRUST_BASE_URL:-$BASE_URL}" # test hook: alternate download location
RAW_URL="${CRUST_RAW_URL:-https://raw.githubusercontent.com/$REPO/$RAW_REF/deploy/alpine}"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT INT TERM

# --- Binary ------------------------------------------------------------------

BIN="crust-$TARGET"
say "Downloading $BIN ($VERSION)"
fetch "$BASE_URL/$BIN" "$TMP/$BIN" \
	|| die "cannot download $BASE_URL/$BIN (does release $VERSION ship static binaries?)"
fetch "$BASE_URL/$BIN.sha256" "$TMP/$BIN.sha256" || die "cannot download the checksum"
(cd "$TMP" && sha256sum -c "$BIN.sha256" >/dev/null) || die "checksum mismatch for $BIN"

WAS_RUNNING=0
rc-service crust status >/dev/null 2>&1 && WAS_RUNNING=1

install -d /usr/local/bin
install -m 0755 "$TMP/$BIN" "$BIN_PATH"
say "Installed $BIN_PATH"

# --- User --------------------------------------------------------------------

if ! getent group crust >/dev/null 2>&1; then
	addgroup -S crust
fi
if ! id crust >/dev/null 2>&1; then
	adduser -S -D -H -h /nonexistent -s /sbin/nologin -G crust crust
	say "Created system user crust"
fi

# --- OpenRC service ----------------------------------------------------------

fetch "$RAW_URL/crust.initd" "$TMP/crust.initd" || die "cannot download crust.initd"
install -m 0755 "$TMP/crust.initd" "$INITD"

CONFIGURED=0
if [ -f "$CONFD" ]; then
	say "Keeping existing $CONFD"
	CONFIGURED=1
else
	fetch "$RAW_URL/crust.confd" "$TMP/crust.confd" || die "cannot download crust.confd"
	# Replace `export VAR=...` / `#export VAR=...` with the values given in the
	# environment, escaped for a double-quoted shell string.
	CONF_VARS="$CONF_VARS" awk '
		BEGIN { n = split(ENVIRON["CONF_VARS"], vars, " ") }
		{
			for (i = 1; i <= n; i++) {
				k = vars[i]
				if ((k in ENVIRON) && ENVIRON[k] != "" && $0 ~ ("^#?export " k "=")) {
					v = ENVIRON[k]
					gsub(/[\\"$`]/, "\\\\&", v)
					$0 = "export " k "=\"" v "\""
				}
			}
			print
		}' "$TMP/crust.confd" >"$TMP/crust.conf.new"
	install -m 0600 "$TMP/crust.conf.new" "$CONFD"
	say "Wrote $CONFD"
	[ -n "${OVEN_HOST:-}" ] && [ -n "${MQTT_HOST:-}" ] && CONFIGURED=1
fi

rc-update add crust default >/dev/null 2>&1 || true

# --- Persist (diskless Alpine) -----------------------------------------------

if command -v lbu >/dev/null 2>&1; then
	lbu include "$BIN_PATH"
	if lbu commit -d >/dev/null 2>&1; then
		say "Saved to the boot media (lbu commit)"
	fi
fi

# --- Start -------------------------------------------------------------------

if [ "${CRUST_NO_START:-0}" = "1" ]; then
	say "Not starting the service (CRUST_NO_START=1)"
elif [ "$WAS_RUNNING" -eq 1 ]; then
	rc-service crust restart
	say "crust upgraded and restarted"
elif [ "$CONFIGURED" -eq 1 ]; then
	rc-service crust start
	say "crust started"
else
	say "Edit $CONFD (OVEN_HOST, OVEN_MAC, MQTT_HOST...), then run:"
	echo "      rc-service crust start"
	command -v lbu >/dev/null 2>&1 && echo "      lbu commit -d"
fi

echo
echo "Logs:   logread -f | grep crust"
echo "Status: rc-service crust status"
