{
  description = "cronos Nix flake (Lean4 + Rust)";

  inputs = {
    # System packages, follows lean4-nix so we stay in sync
    nixpkgs.follows = "lean4-nix/nixpkgs";

    # Lean 4 & Lake
    lean4-nix.url = "github:lenianiva/lean4-nix";

    # Helper: flake-parts for easier outputs
    flake-parts.url = "github:hercules-ci/flake-parts";

    # Rust-related inputs
    fenix = {
      url = "github:nix-community/fenix";
      # Follow lean4-nix nixpkgs so we stay in sync
      inputs.nixpkgs.follows = "lean4-nix/nixpkgs";
    };

    crane.url = "github:ipetkov/crane";
  };

  outputs = inputs @ {
    nixpkgs,
    flake-parts,
    lean4-nix,
    fenix,
    crane,
    ...
  }:
    flake-parts.lib.mkFlake {inherit inputs;} {
      # Systems we want to build for
      systems = [
        "aarch64-darwin"
        "aarch64-linux"
        "x86_64-darwin"
        "x86_64-linux"
      ];

      perSystem = {
        system,
        pkgs,
        ...
      }: let
        # Pins the Rust toolchain
        rustToolchain = fenix.packages.${system}.fromToolchainFile {
          file = ./rust-toolchain.toml;
          sha256 = "sha256-sqSWJDUxc+zaz1nBWMAJKTAGBuGWP25GCftIOlCEAtA=";
        };

        # Rust package
        craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;
        src = craneLib.cleanCargoSource ./.;
        craneArgs = {
          inherit src;
          strictDeps = true;

          # build.rs uses LEAN_SYSROOT to locate lean/lean.h for bindgen
          LEAN_SYSROOT = "${pkgs.lean.lean-all}";
          # bindgen needs libclang to parse C headers
          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";

          buildInputs =
            []
            ++ pkgs.lib.optionals pkgs.stdenv.isDarwin [
              # Additional darwin specific inputs can be set here
              pkgs.libiconv
            ];
        };
        rustPkg = craneLib.buildPackage (craneArgs // {cargoExtraArgs = "--locked";});
        rustPkgTest = craneLib.buildPackage (craneArgs // {cargoExtraArgs = "--locked --features lean-ffi";});

        # Lake test package
        lake2nix = pkgs.callPackage lean4-nix.lake {};
        lakeTest = lake2nix.mkPackage {
          name = "CronosTests";
          src = ./.;
          # Don't run cargo from inside Lake — Crane has already built the
          # staticlib with the `lean-ffi` feature. Comment out the proc call
          # in the `cronos_rs` target so Lake just consumes the symlinked
          # artifact via inputBinFile.
          postPatch = ''
            substituteInPlace lakefile.lean \
              --replace-fail 'proc { cmd := "cargo"' '--proc { cmd := "cargo"'
          '';
          # Link the Rust static lib where Lake's `inputBinFile` expects it.
          postConfigure = ''
            mkdir -p target/release
            ln -s ${rustPkgTest}/lib/libcronos.a target/release/libcronos.a
          '';
        };
      in {
        # Lean overlay
        _module.args.pkgs = import nixpkgs {
          inherit system;
          overlays = [(lean4-nix.readToolchainFile ./lean-toolchain)];
        };

        packages = {
          default = rustPkg;
          test = lakeTest;
        };

        # Provide a unified dev shell with Lean + Rust
        devShells.default = pkgs.mkShell {
          # Add libclang for FFI with rust-bindgen
          LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          packages = with pkgs; [
            clang
            rustToolchain
            rust-analyzer
            lean.lean-all # Includes Lean compiler, lake, stdlib, etc.
          ];
        };

        formatter = pkgs.alejandra;
      };
    };
}
