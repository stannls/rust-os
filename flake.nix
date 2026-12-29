{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay.url = "github:oxalica/rust-overlay";
  };
  outputs = { self, nixpkgs, flake-utils, rust-overlay }:
    flake-utils.lib.eachDefaultSystem
      (system:
        let
          overlays = [ (import rust-overlay) ];
          pkgs = import nixpkgs {
            inherit system overlays;
          };
          rustToolchain = pkgs.rust-bin.nightly.latest.default.override {
            extensions = [ "rust-src" "rust-analyzer" "llvm-tools-preview" ];
          };
          # Runner used by `cargo run` (see .cargo/config.toml), not in nixpkgs.
          cargo-qemu-runner = pkgs.rustPlatform.buildRustPackage rec {
            pname = "cargo-qemu-runner";
            version = "0.1.4";
            src = pkgs.fetchCrate {
              inherit pname version;
              hash = "sha256-yYap6+hWqEFKuVOcxlldHO+7IY/cRWeQI+FWyziiDLs=";
            };
            cargoHash = "sha256-ZPzSf3dDFsWCVEuEVMPeJF5VchuG6DzuJmCs01IQv/Y=";
            nativeBuildInputs = [ pkgs.pkg-config ];
            buildInputs = with pkgs; [ libgit2 openssl zlib ];
          };
          nativeBuildInputs = with pkgs; [ rustToolchain pkg-config cargo-qemu-runner qemu ];
          buildInputs = with pkgs; [ pkg-config xorriso openssl ];
        in
        with pkgs;
        {
          devShells.default = mkShell {
            inherit buildInputs nativeBuildInputs;
          };
        }
      );
}
