{
  pkgs ? import <nixpkgs> { },
}:
pkgs.mkShellNoCC {
  name = "shortener";
  packages = with pkgs; [
    sqlx-cli
    bacon
    cargo
    clippy
    git
    gcc
    rustc
    rust-analyzer
    pkg-config
    sqlite
  ];
}
