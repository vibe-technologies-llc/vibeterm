{
  description = "A terminal for Wayland, drawn with Vulkan and built for low latency";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs:
        let
          lock = pkgs.lib.importTOML ./Cargo.lock;
          version = (builtins.head (builtins.filter (p: p.name == "vibeterm") lock.package)).version;
          vibeterm = pkgs.rustPlatform.buildRustPackage {
            pname = "vibeterm";
            inherit version;
            src = pkgs.lib.cleanSource ./.;

            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [ "--package" "vibeterm" ];
            useNextest = true;
            cargoTestFlags = [
              "--workspace"
              "--exclude"
              "xtask"
              "--exclude"
              "vibeterm-vk"
              "--exclude"
              "vibeterm-font"
              "-E"
              "!test(a_program_that_leads_elsewhere_is_followed_through_a_script_and_another_session)"
            ];

            nativeBuildInputs = [
              pkgs.pkg-config
              pkgs.shader-slang
            ];

            buildInputs = [
              pkgs.wayland
              pkgs.vulkan-loader
            ];

            env.CARGO_BUILD_RUSTFLAGS = "";

            postPatch = ''
              sed -i '/^trim-paths/d' Cargo.toml
            '';

            installPhase = ''
              runHook preInstall
              sh packaging/install.sh "target/${pkgs.stdenv.hostPlatform.rust.rustcTargetSpec}/release" staged
              mkdir -p "$out"
              cp -a staged/usr/. "$out/"
              runHook postInstall
            '';

            postFixup = ''
              patchelf --add-rpath "${pkgs.lib.makeLibraryPath [ pkgs.vulkan-loader ]}" "$out/bin/vibeterm"
            '';

            meta = {
              description = "A terminal for Wayland, drawn with Vulkan and built for low latency";
              homepage = "https://github.com/vibe-technologies-llc/vibeterm";
              license = pkgs.lib.licenses.agpl3Plus;
              mainProgram = "vibeterm";
              platforms = pkgs.lib.platforms.linux;
            };
          };
        in
        {
          inherit vibeterm;
          default = vibeterm;
        });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = [
            pkgs.cargo
            pkgs.cargo-nextest
            pkgs.clippy
            pkgs.pkg-config
            pkgs.rustc
            pkgs.rustfmt
            pkgs.shader-slang
          ];

          buildInputs = [
            pkgs.vulkan-loader
            pkgs.wayland
          ];

          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [
            pkgs.vulkan-loader
            pkgs.wayland
          ];
        };
      });
    };
}
