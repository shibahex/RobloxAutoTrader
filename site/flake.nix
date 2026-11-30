{
  description = "TradebotRBX web settings (Rust server + Rust/WASM page)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
      in
      {
        devShells.default = pkgs.mkShell {
          # nixpkgs' rustc already ships the wasm32-unknown-unknown std.
          # wasm-bindgen-cli must match the wasm-bindgen version pinned in
          # web/Cargo.toml (trunk checks).
          packages = with pkgs; [
            rustc
            cargo
            clippy
            rustfmt
            lld
            trunk
            wasm-bindgen-cli
            binaryen
          ];
        };
      });
}
