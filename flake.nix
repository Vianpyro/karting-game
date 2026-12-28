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
        libx11
        libxcursor
        libxi
        libxkbcommon
        libxrandr
        udev
        vulkan-loader
        wayland
      ];
    in
    {
      devShells.x86_64-linux.docs = pkgs.mkShellNoCC { packages = [ pkgs.typst ]; };
      devShells.x86_64-linux.models = pkgs.mkShellNoCC { packages = [ pkgs.blender ]; };
      devShells.x86_64-linux.default = pkgs.mkShell {
        packages = with pkgs; [
          (rust-bin.fromRustupToolchainFile ./rust-toolchain.toml)
          actionlint
          blender
          cargo-deny
          cargo-fuzz
          cargo-llvm-cov
          cargo-mutants
          cargo-nextest
          clang
          jq
          mold
          nodejs_latest
          pkg-config
          shellcheck
          typst
          xdotool
          xvfb-run
          zizmor
        ];
        buildInputs = libraries;
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath libraries;
        CHROMIUM = pkgs.lib.getExe pkgs.chromium;
      };
      formatter.x86_64-linux = pkgs.nixfmt;
    };
}
