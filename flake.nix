{
  description = "Linux driver for the Ant Esports GCB200 GPU-bracket LCD";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
    in
    {
      nixosModules.default = import ./nix/module.nix;
      nixosModules.gcb200 = self.nixosModules.default;

      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          py = pkgs.python3.withPackages (ps: [ ps.pyserial ]);
        in
        {
          default = pkgs.writeShellApplication {
            name = "gcb200";
            runtimeInputs = [ py ];
            text = ''
              exec ${py}/bin/python3 ${./gcb200.py} "$@"
            '';
          };
        }
      );

      apps = forAllSystems (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/gcb200";
        };
      });
    };
}
