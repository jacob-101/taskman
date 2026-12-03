#!/bin/sh
set -eu

REPO="jacob-101/taskman"
BIN_NAME="taskman"
VERSION="${TASKMAN_VERSION:-latest}"

info() {
  printf '%s\n' "$*"
}

err() {
  printf 'Error: %s\n' "$*" >&2
  exit 1
}

detect_target() {
  os=$(uname -s 2>/dev/null || echo "")
  arch=$(uname -m 2>/dev/null || echo "")

  case "$os" in
    Darwin) os_part="macos" ;;
    Linux)  os_part="linux" ;;
    *) err "Unsupported OS: $os (taskman supports macOS and Linux)" ;;
  esac

  case "$arch" in
    x86_64|amd64)       arch_part="x86_64" ;;
    arm64|aarch64)      arch_part="arm64" ;;
    *) err "Unsupported architecture: $arch (supported: x86_64, arm64)" ;;
  esac

  printf '%s-%s' "$os_part" "$arch_part"
}

choose_install_dir() {
  if [ -n "${TASKMAN_INSTALL_DIR:-}" ]; then
    printf '%s' "$TASKMAN_INSTALL_DIR"
    return
  fi
  if [ -n "${PREFIX:-}" ]; then
    printf '%s/bin' "$PREFIX"
    return
  fi
  if [ -w "/usr/local/bin" ]; then
    printf '/usr/local/bin'
  else
    printf '%s/.local/bin' "$HOME"
  fi
}

download_file() {
  url="$1"
  dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url" -o "$dest"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" "$url"
  else
    err "Neither curl nor wget is installed."
  fi
}

install_from_local_source() {
  if [ -f "./Cargo.toml" ] && grep -q 'name = "taskman"' ./Cargo.toml 2>/dev/null; then
    if command -v cargo >/dev/null 2>&1; then
      info "Building taskman from local source..."
      cargo build --release --locked
      mkdir -p "$INSTALL_DIR"
      cp "target/release/$BIN_NAME" "$INSTALL_DIR/$BIN_NAME"
      chmod +x "$INSTALL_DIR/$BIN_NAME"
      return 0
    fi
  fi
  return 1
}

install_from_release() {
  target="$1"
  asset="${BIN_NAME}-${target}.tar.gz"
  if [ "$VERSION" = "latest" ]; then
    url="https://github.com/${REPO}/releases/latest/download/${asset}"
  else
    url="https://github.com/${REPO}/releases/download/${VERSION}/${asset}"
  fi

  tmp_dir=$(mktemp -d 2>/dev/null || mktemp -d -t taskman)
  trap 'rm -rf "$tmp_dir"' EXIT INT TERM

  info "Downloading $BIN_NAME ($target) from $url..."
  if ! download_file "$url" "$tmp_dir/$asset"; then
    return 1
  fi

  tar -xzf "$tmp_dir/$asset" -C "$tmp_dir"
  [ -f "$tmp_dir/$BIN_NAME" ] || err "Release archive did not contain $BIN_NAME"

  mkdir -p "$INSTALL_DIR"
  cp "$tmp_dir/$BIN_NAME" "$INSTALL_DIR/$BIN_NAME"
  chmod +x "$INSTALL_DIR/$BIN_NAME"
  return 0
}

build_from_github_source() {
  if ! command -v cargo >/dev/null 2>&1; then
    return 1
  fi
  info "Prebuilt binary not available yet; installing from GitHub source via cargo..."
  cargo install --git "https://github.com/${REPO}.git" --locked --root "${TASKMAN_CARGO_ROOT:-$HOME/.local}"
  return 0
}

INSTALL_DIR=$(choose_install_dir)
TARGET=$(detect_target)

if ! install_from_local_source; then
  if ! install_from_release "$TARGET"; then
    if ! build_from_github_source; then
      err "Could not download prebuilt binary for $TARGET and 'cargo' is not installed."
    fi
  fi
fi

info ""
info "Installed $BIN_NAME to: $INSTALL_DIR/$BIN_NAME"

case ":${PATH}:" in
  *":${INSTALL_DIR}:"*)
    info "Run 'taskman' to start!"
    ;;
  *)
    info "Add $INSTALL_DIR to your PATH to run '$BIN_NAME' from anywhere:"
    info "  export PATH=\"$INSTALL_DIR:\$PATH\""
    ;;
esac
