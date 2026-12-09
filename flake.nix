{
  description = "esp-miner-rs-debug: the debug reports of esp-miner-rs miners, kept and shown publicly by a Cloudflare Worker";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # The Rust toolchain of rust-toolchain.toml (stable, with the wasm32 target of the Worker).
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      workspace = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package;
      # the sources of the native crates
      src =
        lib:
        lib.fileset.toSource {
          root = ./.;
          fileset = lib.fileset.unions [
            ./Cargo.toml
            ./Cargo.lock
            ./crates
          ];
        };
    in
    {
      # the native crate, built and tested: the format, its checks and the pages
      checks = forAllSystems (pkgs: {
        emrd-core = pkgs.rustPlatform.buildRustPackage {
          pname = "emrd-core";
          inherit (workspace) version;
          src = src pkgs.lib;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "--package=emrd-core" ];
          cargoTestFlags = [ "--package=emrd-core" ];
          # a library: nothing to install
          installPhase = ''
            runHook preInstall
            mkdir -p $out
            runHook postInstall
          '';
          meta = {
            description = "The debug reports of esp-miner-rs: their format, its checks and the public pages";
            license = pkgs.lib.licenses.gpl3Plus;
          };
        };
      });

      devShells = forAllSystems (
        pkgs:
        let
          rust = (rust-overlay.lib.mkRustBin { } pkgs).fromRustupToolchainFile ./rust-toolchain.toml;
        in
        {
          default = pkgs.mkShell {
            packages = [
              rust
              # the Worker: built by worker-build (wasm-bindgen of the version wasm-bindgen's
              # crate has in Cargo.lock), deployed and run locally by wrangler
              pkgs.worker-build
              pkgs.wasm-bindgen-cli_0_2_130
              pkgs.binaryen
              pkgs.esbuild
              pkgs.wrangler
              pkgs.rust-analyzer
            ];
          };
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
