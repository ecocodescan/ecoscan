#!/usr/bin/env bash
# Ecoscan (ecoCode Rules Engine) Cross-Platform Installer
# Supports macOS (Apple Silicon / Intel), Linux (Debian/Ubuntu/Fedora/RHEL/Arch/Alpine),
# and Windows (WSL2 / Git Bash / MSYS2).
#
# Quick install from remote repository:
#   curl -fsSL https://raw.githubusercontent.com/gnanendra-bogireddy/ecoscan/main/ecoscan-cli/install.sh | bash
# Or install directly from a local checkout:
#   ./install.sh

set -euo pipefail

ECOSCAN_VERSION="${ECOSCAN_VERSION:-0.0.1}"
ECOSCAN_INSTALL_DIR="${ECOSCAN_INSTALL_DIR:-$HOME/.local/bin}"
ECOSCAN_REPO_SLUG="${ECOSCAN_REPO_SLUG:-gnanendra-bogireddy/ecoscan}"
ECOSCAN_REPO_URL="${ECOSCAN_REPO_URL:-https://github.com/${ECOSCAN_REPO_SLUG}.git}"
ECOSCAN_RELEASE_URL="${ECOSCAN_RELEASE_URL:-https://github.com/${ECOSCAN_REPO_SLUG}/releases/download}"
ECOSCAN_REF="${ECOSCAN_REF:-main}"
AUTO_YES="${ECOSCAN_YES:-0}"
FROM_SOURCE=""
FORCE_SOURCE=0
BINARY_ONLY=0
UNINSTALL=0

log()  { printf '[ecoscan-install] %s\n' "$*"; }
warn() { printf '[ecoscan-install] WARN: %s\n' "$*" >&2; }
die()  { printf '[ecoscan-install] ERROR: %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<EOF
Ecoscan Installer (v${ECOSCAN_VERSION})

Installs a pre-built machine-native \`ecoscan\` executable when available (no Rust
toolchain required). Falls back to compiling from source with Cargo only when
no release artifact matches or --build-from-source / --from-source is passed.

Usage:
  install.sh [OPTIONS]

Options:
  --binary-only        Never install a compiler or build from source
  --prefix <dir>       Install binary directory (default: \$HOME/.local/bin)
  --version <ver>      Release version to download (default: ${ECOSCAN_VERSION})
  --from-source <dir>  Build & install from an existing local source directory
  --build-from-source  Force compilation from source via Cargo instead of release binary
  --repo <url>         Git repository URL used when building from source
  --ref <branch/tag>   Git ref to checkout when cloning from source (default: main)
  --yes                Non-interactive mode (accept prompts)
  --uninstall          Remove installed ecoscan binary
  -h, --help           Show this help message
  -V                   Show installer & target Ecoscan version
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --binary-only) BINARY_ONLY=1; shift ;;
    --prefix)
      [[ $# -ge 2 ]] || die "--prefix requires a directory argument"
      ECOSCAN_INSTALL_DIR="$2"
      shift 2
      ;;
    --version|-v)
      if [[ $# -ge 2 ]] && [[ "$2" != -* ]]; then
        ECOSCAN_VERSION="${2#v}"
        shift 2
      else
        printf 'ecoscan installer targeting version %s\n' "$ECOSCAN_VERSION"
        exit 0
      fi
      ;;
    --from-source)
      [[ $# -ge 2 ]] || die "--from-source requires a directory argument"
      FROM_SOURCE="$2"
      FORCE_SOURCE=1
      shift 2
      ;;
    --build-from-source)
      FORCE_SOURCE=1
      shift
      ;;
    --repo)
      [[ $# -ge 2 ]] || die "--repo requires a repository URL"
      ECOSCAN_REPO_URL="$2"
      shift 2
      ;;
    --ref)
      [[ $# -ge 2 ]] || die "--ref requires a branch or tag"
      ECOSCAN_REF="$2"
      shift 2
      ;;
    --yes|-y)
      AUTO_YES=1
      shift
      ;;
    --uninstall)
      UNINSTALL=1
      shift
      ;;
    -V)
      printf 'ecoscan installer targeting version %s\n' "$ECOSCAN_VERSION"
      exit 0
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "Unknown option: $1 (run with --help for usage)"
      ;;
  esac
done

detect_os() {
  local uname_s
  uname_s="$(uname -s 2>/dev/null || echo unknown)"
  case "$uname_s" in
    Darwin) echo "macos" ;;
    Linux)  echo "linux" ;;
    MINGW*|MSYS*|CYGWIN*) echo "windows" ;;
    *) echo "unknown" ;;
  esac
}

detect_arch() {
  local uname_m
  uname_m="$(uname -m 2>/dev/null || echo unknown)"
  case "$uname_m" in
    x86_64|amd64) echo "x86_64" ;;
    arm64|aarch64) echo "aarch64" ;;
    *) echo "$uname_m" ;;
  esac
}

has_cmd() {
  command -v "$1" >/dev/null 2>&1
}

ensure_system_prereqs() {
  local os="$1"
  local missing=()

  has_cmd curl || missing+=("curl")
  has_cmd git  || missing+=("git")

  if [[ "$os" == "macos" ]]; then
    if ! xcode-select -p >/dev/null 2>&1 && ! has_cmd clang; then
      warn "Apple Command Line Tools (clang linker) not found."
      log "Installing Xcode Command Line Tools (you may need to confirm the system dialog)..."
      xcode-select --install || true
    fi
  elif [[ "$os" == "linux" ]]; then
    if ! has_cmd cc && ! has_cmd gcc && ! has_cmd clang; then
      missing+=("gcc")
    fi
  fi

  if [[ ${#missing[@]} -gt 0 ]]; then
    warn "Missing prerequisite(s): ${missing[*]}"
    if [[ "$os" == "linux" ]]; then
      if has_cmd apt-get; then
        log "Suggested install: sudo apt-get update && sudo apt-get install -y build-essential curl git pkg-config"
        if [[ "$AUTO_YES" == "1" ]] && has_cmd sudo; then
          sudo apt-get update && sudo apt-get install -y build-essential curl git pkg-config
          return
        fi
      elif has_cmd dnf; then
        log "Suggested install: sudo dnf install -y gcc curl git"
        if [[ "$AUTO_YES" == "1" ]] && has_cmd sudo; then
          sudo dnf install -y gcc curl git
          return
        fi
      elif has_cmd apk; then
        log "Suggested install: sudo apk add --no-cache build-base curl git"
        if [[ "$AUTO_YES" == "1" ]] && has_cmd sudo; then
          sudo apk add --no-cache build-base curl git
          return
        fi
      elif has_cmd pacman; then
        log "Suggested install: sudo pacman -S --needed base-devel curl git"
        if [[ "$AUTO_YES" == "1" ]] && has_cmd sudo; then
          sudo pacman -S --needed --noconfirm base-devel curl git
          return
        fi
      fi
    elif [[ "$os" == "macos" ]] && has_cmd brew; then
      log "Suggested install: brew install ${missing[*]}"
      if [[ "$AUTO_YES" == "1" ]]; then
        brew install "${missing[@]}"
        return
      fi
    fi
    die "Please install missing prerequisites (${missing[*]}) and re-run install.sh"
  fi
}

ensure_rust_toolchain() {
  if [[ -f "$HOME/.cargo/env" ]]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
  fi

  if has_cmd cargo && has_cmd rustc; then
    log "Found Rust toolchain: $(rustc --version)"
    return 0
  fi

  log "Rust (rustc / cargo) not found. Installing via official rustup..."
  has_cmd curl || die "curl is required to download rustup (https://sh.rustup.rs)"

  local rustup_flags=("-y" "--default-toolchain" "stable")
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- "${rustup_flags[@]}"

  if [[ -f "$HOME/.cargo/env" ]]; then
    # shellcheck disable=SC1091
    source "$HOME/.cargo/env"
  fi

  has_cmd cargo || die "Cargo still unavailable after rustup installation. Check \$HOME/.cargo/bin."
  log "Installed Rust toolchain: $(rustc --version)"
}

is_local_ecoscan_repo() {
  local dir="$1"
  [[ -f "$dir/Cargo.toml" ]] && grep -Eq 'name = "ecoscan(-cli)?"' "$dir/Cargo.toml" 2>/dev/null
}

resolve_target_triple() {
  local os="$1"
  local arch="$2"
  case "${os}:${arch}" in
    macos:aarch64) echo "aarch64-apple-darwin" ;;
    macos:x86_64)  echo "x86_64-apple-darwin" ;;
    linux:x86_64)  echo "x86_64-unknown-linux-musl" ;;
    linux:aarch64) echo "aarch64-unknown-linux-gnu" ;;
    windows:x86_64) echo "x86_64-pc-windows-msvc" ;;
    *) echo "" ;;
  esac
}

verify_sha256() {
  local file="$1"
  local checksum_file="$2"
  local expected actual
  expected="$(awk '{print $1}' "$checksum_file" | head -n 1)"
  [[ -n "$expected" ]] || return 1
  if has_cmd sha256sum; then
    actual="$(sha256sum "$file" | awk '{print $1}')"
  elif has_cmd shasum; then
    actual="$(shasum -a 256 "$file" | awk '{print $1}')"
  else
    warn "SHA-256 verification unavailable"
    return 1
  fi
  [[ "$expected" == "$actual" ]]
}

try_install_prebuilt_binary() {
  local os="$1"
  local arch="$2"
  local target_bin="$3"
  local exe_suffix="$4"
  local triple
  triple="$(resolve_target_triple "$os" "$arch")"
  [[ -n "$triple" ]] || return 1
  has_cmd curl || return 1

  local ext="tar.gz"
  [[ "$os" == "windows" ]] && ext="zip"

  local tag="v${ECOSCAN_VERSION#v}"
  local asset="ecoscan-${tag}-${triple}.${ext}"
  local url="${ECOSCAN_RELEASE_URL}/${tag}/${asset}"
  local sum_url="${url}.sha256"

  local dl_dir
  dl_dir="$(mktemp -d)"
  log "Checking pre-built native executable: ${asset} (no Rust required)..."
  if ! curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 --connect-timeout 5 -o "${dl_dir}/${asset}" "$url" 2>/dev/null; then
    rm -rf "$dl_dir"
    return 1
  fi

  if curl --proto '=https' --proto-redir '=https' -fsSL --connect-timeout 5 -o "${dl_dir}/${asset}.sha256" "$sum_url" 2>/dev/null; then
    verify_sha256 "${dl_dir}/${asset}" "${dl_dir}/${asset}.sha256" || {
      rm -rf "$dl_dir"
      die "SHA-256 verification failed for ${asset}"
    }
    log "Verified SHA-256 checksum for ${asset}"
  else
    rm -rf "$dl_dir"
    die "Release checksum unavailable for ${asset}"
  fi

  if [[ "$ext" == "zip" ]]; then
    has_cmd unzip || {
      rm -rf "$dl_dir"
      return 1
    }
    unzip -q -o "${dl_dir}/${asset}" -d "$dl_dir"
  else
    tar -xzf "${dl_dir}/${asset}" -C "$dl_dir"
  fi

  local extracted
  extracted="$(find "$dl_dir" -type f -name "ecoscan${exe_suffix}" | head -n 1 || true)"
  if [[ -z "$extracted" ]] || [[ ! -f "$extracted" ]]; then
    rm -rf "$dl_dir"
    return 1
  fi

  mkdir -p "$ECOSCAN_INSTALL_DIR"
  cp "$extracted" "$target_bin"
  chmod +x "$target_bin"
  rm -rf "$dl_dir"
  return 0
}

main() {
  local exe_suffix=""
  local os arch
  os="$(detect_os)"
  arch="$(detect_arch)"
  if [[ "$os" == "windows" ]]; then
    exe_suffix=".exe"
  fi

  local target_bin="${ECOSCAN_INSTALL_DIR}/ecoscan${exe_suffix}"

  if [[ "$UNINSTALL" == "1" ]]; then
    if [[ -f "$target_bin" ]]; then
      rm -f "$target_bin"
      log "Removed $target_bin"
    else
      log "No existing ecoscan binary at $target_bin"
    fi
    exit 0
  fi

  log "Installing Ecoscan v${ECOSCAN_VERSION} (${os}/${arch}) into ${ECOSCAN_INSTALL_DIR}..."

  tmp_dir=""
  cleanup() {
    if [[ -n "${tmp_dir:-}" ]] && [[ -d "$tmp_dir" ]]; then
      rm -rf "$tmp_dir"
    fi
  }
  trap cleanup EXIT

  local installed=0

  # Fast path 1: If already inside an ecoscan checkout with a compiled release binary, reuse it cleanly
  if [[ "$FORCE_SOURCE" == "0" ]] && is_local_ecoscan_repo "$(pwd)" && [[ -x "$(pwd)/target/release/ecoscan${exe_suffix}" ]]; then
    log "Installing pre-compiled local executable from ./target/release/ecoscan${exe_suffix}..."
    mkdir -p "$ECOSCAN_INSTALL_DIR"
    cp "$(pwd)/target/release/ecoscan${exe_suffix}" "$target_bin"
    chmod +x "$target_bin"
    installed=1
  fi

  # Fast path 2: Download pre-built native release binary directly (no Rust required on host)
  if [[ "$installed" == "0" ]] && [[ "$FORCE_SOURCE" == "0" ]]; then
    if try_install_prebuilt_binary "$os" "$arch" "$target_bin" "$exe_suffix"; then
      installed=1
    else
      warn "Pre-built release binary not available for ${os}/${arch}; falling back to building from source..."
    fi
  fi

  # Fallback path: compile natively from source via Cargo
  if [[ "$installed" == "0" ]]; then
    [[ "$BINARY_ONLY" == 0 ]] || die "No native release for $os/$arch at the configured release URL"
    ensure_system_prereqs "$os"
    ensure_rust_toolchain

    local src_dir=""
    if [[ -n "$FROM_SOURCE" ]]; then
      is_local_ecoscan_repo "$FROM_SOURCE" || die "No ecoscan Cargo.toml found in $FROM_SOURCE"
      src_dir="$FROM_SOURCE"
    elif is_local_ecoscan_repo "$(pwd)"; then
      src_dir="$(pwd)"
    else
      local script_dir
      script_dir="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd)"
      if is_local_ecoscan_repo "$script_dir"; then
        src_dir="$script_dir"
      fi
    fi

    if [[ -z "$src_dir" ]]; then
      tmp_dir="$(mktemp -d)"
      log "Fetching Ecoscan source from ${ECOSCAN_REPO_URL} (${ECOSCAN_REF})..."
      git clone --depth 1 --branch "$ECOSCAN_REF" "$ECOSCAN_REPO_URL" "$tmp_dir/ecoscan"
      src_dir="$tmp_dir/ecoscan/ecoscan-cli"
      is_local_ecoscan_repo "$src_dir" || die "CLI sources missing from remote checkout"
    else
      log "Building from local source directory: $src_dir"
    fi

    log "Compiling release binary with Cargo..."
    (
      cd "$src_dir"
      cargo build --release --locked
    )

    local built_bin="${src_dir}/target/release/ecoscan${exe_suffix}"
    [[ -f "$built_bin" ]] || die "Release binary missing at $built_bin"

    mkdir -p "$ECOSCAN_INSTALL_DIR"
    cp "$built_bin" "$target_bin"
    chmod +x "$target_bin"
  fi

  log "Successfully installed Ecoscan to $target_bin"
  "$target_bin" -v

  install_shell_completions "$target_bin"

  case ":${PATH}:" in
    *":${ECOSCAN_INSTALL_DIR}:"*) ;;
    *)
      echo ""
      warn "${ECOSCAN_INSTALL_DIR} is not currently in your PATH."
      log "Add it permanently with:"
      echo "  export PATH=\"${ECOSCAN_INSTALL_DIR}:\$PATH\""
      ;;
  esac

  echo ""
  log "Try it now:"
  echo "  ecoscan"
  echo "  ecoscan scan ."
  echo "  ecoscan scan --staged --max-critical 0"
  echo "  ecoscan fix --dry-run ."
  echo "  ecoscan audit ."
  echo "  ecoscan completions zsh    # bash | zsh | fish | powershell | elvish"
  echo "  ecoscan estimate . --instance m6i.xlarge"
  echo "  ecoscan scan . --html ecoscan-report.html"
}

install_shell_completions() {
  local bin="$1"
  local installed_any=0

  if [[ -d "${HOME}/.zsh/completions" ]] || [[ "${SHELL:-}" == *zsh* ]]; then
    mkdir -p "${HOME}/.zsh/completions" 2>/dev/null || true
    if "$bin" completions zsh > "${HOME}/.zsh/completions/_ecoscan" 2>/dev/null; then
      log "Installed Zsh completions -> ${HOME}/.zsh/completions/_ecoscan"
      installed_any=1
    fi
  fi

  local bash_dir="${XDG_DATA_HOME:-${HOME}/.local/share}/bash-completion/completions"
  if [[ -d "$bash_dir" ]] || [[ "${SHELL:-}" == *bash* ]]; then
    mkdir -p "$bash_dir" 2>/dev/null || true
    if "$bin" completions bash > "${bash_dir}/ecoscan" 2>/dev/null; then
      log "Installed Bash completions -> ${bash_dir}/ecoscan"
      installed_any=1
    fi
  fi

  local fish_dir="${XDG_CONFIG_HOME:-${HOME}/.config}/fish/completions"
  if [[ -d "$fish_dir" ]] || [[ "${SHELL:-}" == *fish* ]]; then
    mkdir -p "$fish_dir" 2>/dev/null || true
    if "$bin" completions fish > "${fish_dir}/ecoscan.fish" 2>/dev/null; then
      log "Installed Fish completions -> ${fish_dir}/ecoscan.fish"
      installed_any=1
    fi
  fi

  if [[ "$installed_any" == "0" ]]; then
    log "Generate shell completions manually via: ecoscan completions bash|zsh|fish"
  fi
}

main
