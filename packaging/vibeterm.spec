Name:           vibeterm
Version:        0.1.0
Release:        1%{?dist}
Summary:        A terminal for Wayland, drawn with Vulkan and built for low latency
License:        AGPL-3.0-or-later
URL:            https://github.com/vibe-technologies-llc/vibeterm
Source0:        %{name}-%{version}.tar.gz
ExclusiveArch:  x86_64 aarch64

%ifarch x86_64
%global rust_baseline x86-64-v3
%else
%global rust_baseline generic
%endif
%global debug_package %{nil}
%bcond distro_rust 1

BuildRequires:  gcc
BuildRequires:  pkgconf-pkg-config
BuildRequires:  wayland-devel
%if %{with distro_rust}
BuildRequires:  cargo
BuildRequires:  rust
%endif
Requires:       hicolor-icon-theme
Requires:       vulkan-loader
Requires:       (dejavu-sans-mono-fonts or google-noto-sans-mono-vf-fonts or google-noto-sans-mono-fonts or liberation-mono-fonts or adwaita-mono-fonts or jetbrains-mono-fonts)
Recommends:     mesa-vulkan-drivers
Recommends:     google-noto-color-emoji-fonts
Recommends:     xdg-utils

%description
vibeterm is a terminal emulator for Wayland. It draws with Vulkan, shows a key
pressed at the next refresh, and has the pictures, keys and notifications that
coding harnesses ask for.

%prep
%autosetup

%build
export RUSTFLAGS="-C target-cpu=%{rust_baseline}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}"
sh packaging/trained.sh cargo build --locked --release --package vibeterm

%install
sh packaging/install.sh "${CARGO_TARGET_DIR:-target}/release" %{buildroot} usr/share/licenses/%{name}

%files
%license %{_datadir}/licenses/%{name}/LICENSE
%doc %{_datadir}/doc/%{name}/README.md
%{_bindir}/vibeterm
%{_datadir}/applications/vibeterm.desktop
%{_datadir}/icons/hicolor/scalable/apps/vibeterm.svg
%{_datadir}/metainfo/org.vibeterm.Vibeterm.metainfo.xml
%{_mandir}/man1/vibeterm.1*
%{_mandir}/man5/vibeterm-config.5*
%{_datadir}/bash-completion/completions/vibeterm
%{_datadir}/zsh/site-functions/_vibeterm
%{_datadir}/fish/vendor_completions.d/vibeterm.fish

%changelog
* Tue Dec 29 2026 vibeterm - 0.1.0-1
- The first package
