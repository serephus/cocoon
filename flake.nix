{
  description = "Cocoon - a self-hostable time-locked pastebin (Telegram bot + web)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crate2nix = {
      url = "github:nix-community/crate2nix";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.cachix.inputs.nixpkgs.follows = "nixpkgs";
    };
    nixit = {
      url = "github:serephus/nixit";
      inputs.nixpkgs.follows = "nixpkgs";
      inputs.flake-utils.follows = "flake-utils";
      inputs.rust-overlay.follows = "rust-overlay";
      inputs.crate2nix.follows = "crate2nix";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      nixit,
      rust-overlay,
      crate2nix,
      ...
    }:
    {
      # Repository settings, applied with `nix run github:serephus/nixit`.
      githubRepositories.cocoon = nixit.lib.githubRepository {
        owner = "serephus";
        name = "cocoon";

        description = "A self-hostable time-locked pastebin with a Telegram bot and web frontend: send content with a UTC timestamp and it stays private until then.";
        homepage = "https://github.com/serephus/cocoon";
        topics = [
          "rust"
          "telegram"
          "telegram-bot"
          "pastebin"
          "time-lock"
          "self-hosted"
          "redb"
        ];
        visibility = "public";

        features = {
          wiki.enable = false;
          issues.enable = true;
          projects.enable = false;
          discussions.enable = false;
        };

        is_template = false;
        is_archived = false;
        allow_forking = true;

        pull = {
          merge.enable = true;
          squash.enable = false;
          rebase.enable = false;
          auto_merge = true;
          delete_branch_on_merge = true;
          update_branch = true;
        };

        actions = {
          enable = true;
          policy = "all";
          default_token_permissions = "read";
          allow_pr_approval = false;
        };

        rulesets = {
          default = {
            enforcement = "active";
            conditions.ref_name.include = [ "~DEFAULT_BRANCH" ];
            rules = [
              { type = "deletion"; }
              { type = "non_fast_forward"; }
            ];
          };
          pr = {
            enforcement = "active";
            bypass_actors = [
              {
                actor_id = 10562;
                actor_type = "integration";
                bypass_mode = "exempt";
              }
            ];
            conditions.ref_name.include = [ "~DEFAULT_BRANCH" ];
            rules = [
              {
                type = "required_status_checks";
                parameters = {
                  strict_required_status_checks_policy = true;
                  required_status_checks = [
                    { "context" = "ubuntu-latest-x86_64-unknown-linux-gnu-nightly"; }
                    { "context" = "ubuntu-latest-x86_64-unknown-linux-gnu-stable"; }
                    { "context" = "Mergify Merge Protections"; integration_id = 10562; }
                  ];
                };
              }
            ];
          };
        };
      };

      # NixOS module. The package defaults to this flake's build for the
      # host system, but can be overridden via services.cocoon-paste.package.
      nixosModules.default =
        { lib, pkgs, ... }:
        {
          imports = [ ./nix/module.nix ];
          services.cocoon-paste.package =
            lib.mkDefault self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        };
    }
    // flake-utils.lib.eachDefaultSystem (
      system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
        };
        rust = pkgs.rust-bin.stable.latest.default.override {
          extensions = [
            "rust-src"
            "rustfmt"
            "clippy"
            "rust-analyzer"
          ];
        };
        rustBuild = pkgs.rust-bin.stable.latest.minimal;

        cargoNix = pkgs.callPackage (crate2nix.tools.${system}.generatedCargoNix {
          name = "cocoon";
          src = ./.;
        }) {
          buildRustCrateForPkgs =
            pkgs':
            pkgs'.buildRustCrate.override {
              rustc = rustBuild;
              cargo = rustBuild;
            };
        };
      in
      {
        packages.default = (cargoNix.rootCrate.build).overrideAttrs (old: {
          meta = (old.meta or { }) // {
            description = "A self-hostable time-locked pastebin (Telegram bot + web)";
            homepage = "https://github.com/serephus/cocoon";
            # GLWT is not in nixpkgs, so declare it inline.
            license = {
              shortName = "GLWT";
              fullName = "GLWT(Good Luck With That) Public License";
              free = true;
              url = "https://github.com/serephus/cocoon/blob/main/LICENSE";
            };
            mainProgram = "cocoon";
            maintainers = [
              {
                name = "serephus";
                email = "i@sereph.us";
                github = "serephus";
              }
            ];
          };
        });
        devShells.default =
          with pkgs;
          mkShell {
            name = "cocoon";
            buildInputs = [
              rust
              cargo-deny
            ];
          };
      }
    );
}
