{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { nixpkgs, rust-overlay, ... }:
    let
      pkgs = import nixpkgs {
        system = "x86_64-linux";
        overlays = [ rust-overlay.overlays.default ];
      };
      libraries = with pkgs; [
        alsa-lib
        libxkbcommon
        udev
        vulkan-loader
        wayland
      ];
    in
    {
      devShells.x86_64-linux.default = pkgs.mkShell {
        packages = with pkgs; [
          (rust-bin.fromRustupToolchainFile ./rust-toolchain.toml)
          blender
          clang
          mold
          nodejs_latest
          pkg-config
          typst
        ];
        buildInputs = libraries;
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath libraries;
      };
      formatter.x86_64-linux = pkgs.nixfmt;
    };
}
