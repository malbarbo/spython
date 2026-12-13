{
  description = "spython: the tools of the build, the checks and the tests";

  # The stable release, locked by flake.lock, so an update brings only fixes.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  # The CPython 3.13.5 that the expected output of the tests follows. Its
  # dataclasses.py and enum.py have the lines of the frames the compiler
  # copies, and 3.13.15 and later change the suggestion of a NameError in a
  # module of many names. nixos-26.11 has 3.13.18.
  inputs.nixpkgs-python313.url = "github:NixOS/nixpkgs/nixos-25.05";

  # The Rust of nixpkgs has no standard library for the wasm targets, which
  # `make wasm` and `compiler/builtins` build for.
  inputs.rust-overlay = {
    url = "github:oxalica/rust-overlay";
    inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs =
    {
      self,
      nixpkgs,
      nixpkgs-python313,
      rust-overlay,
    }:
    let
      # The machine the tests run on; the release builds the other targets in
      # CI, outside the flake.
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
      };
      rust = pkgs.rust-bin.stable."1.100.1".default.override {
        # llvm-tools gives the llvm-cov and llvm-profdata that cargo-llvm-cov
        # needs, of the LLVM that this rustc uses.
        extensions = [
          "clippy"
          "llvm-tools"
          "rustfmt"
        ];
        targets = [
          "wasm32-unknown-unknown"
          "wasm32-wasip1"
        ];
      };
      # The expected output of the tests follows CPython 3.13, except for
      # the annotations and pygments, which follow 3.14.
      python313 = nixpkgs-python313.legacyPackages.${system}.python313;
      python314 = pkgs.python314;
    in
    {
      # mkShell, not mkShellNoCC: xz-sys builds C with cc.
      devShells.${system}.default = pkgs.mkShell {
        packages = [
          # First, so its python3 comes before the one of 3.14 on the PATH,
          # for the tests of compiler/builtins that call python3.
          python313
          python314
          rust
        ]
        ++ (with pkgs; [
          binaryen
          cargo-llvm-cov
          deno
          git
          # libffi-sys, which the ctypes of RustPython pulls in, links it.
          libffi
          pandoc
          ruff
          wasmtime
        ]);
        PYTHON = "${python313}/bin/python3";
        PYTHON314 = "${python314}/bin/python3.14";
      };
    };
}
