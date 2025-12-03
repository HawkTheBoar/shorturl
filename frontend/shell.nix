{
  pkgs ? import <nixpkgs> { },
}:
pkgs.mkShellNoCC {
  name = "shortener";
  packages = with pkgs; [
    nodejs
    git
    gcc
    pkg-config
  ];
}
