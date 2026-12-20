{
  description = "Taypeer desktop for Linux";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/458eea23fac6699754aa45b16e705cbb3ce75ef3";
  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      libraries = with pkgs; [ wayland libxkbcommon libxcb fontconfig freetype vulkan-loader libGL glib openssl ];
      fontsConf = pkgs.makeFontsConf {
        fontDirectories = [ (pkgs.ibm-plex.override { families = [ "sans" "mono" ]; }) pkgs.noto-fonts pkgs.noto-fonts-color-emoji ];
      };
      rust = pkgs.rustPackages_1_100;
      package = rust.rustPlatform.buildRustPackage {
        pname = "taypeer";
        version = "0.1.0";
        src = pkgs.lib.cleanSourceWith {
          src = ./.;
          filter = path: type:
            let
              name = builtins.baseNameOf path;
              relative = pkgs.lib.removePrefix (toString ./. + "/") path;
              top = builtins.head (pkgs.lib.splitString "/" relative);
              buildSource = builtins.elem top [ "Cargo.toml" "Cargo.lock" "rust-toolchain.toml" ".cargo" "apps" "crates" "vendor" "resources" ];
            in (path == toString ./. || buildSource)
              && !(builtins.elem name [ ".git" ".cache" ".codex" "target" "ref" "node_modules" "artifacts" "result" ]);
        };
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = with pkgs; [ pkg-config makeWrapper imagemagick ];
        buildInputs = libraries;
        cargoBuildFlags = [ "-p" "taypeer" "--bin" "taypeer" ];
        # UI fixture workers and public demo credentials are gated by ui-test-support.
        doCheck = false;
        postInstall = ''
          install -Dm644 ${./resources/lucide/LICENSE} $out/share/licenses/taypeer/LICENSE-LUCIDE.txt
          install -Dm644 ${./resources/fonts/inter/LICENSE.txt} $out/share/licenses/taypeer/LICENSE-INTER.txt
          install -Dm644 ${./nix/io.taypeer.Taypeer.desktop} $out/share/applications/io.taypeer.Taypeer.desktop
          mkdir -p $out/share/icons/hicolor/256x256/apps
          magick ${./resources/taypeer.png} -resize 256x256 $out/share/icons/hicolor/256x256/apps/io.taypeer.Taypeer.png
        '';
        postFixup = ''
          wrapProgram $out/bin/taypeer \
            --suffix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath libraries} \
            --set FONTCONFIG_FILE ${fontsConf}
        '';
        meta = { description = "Taypeer password database manager"; mainProgram = "taypeer"; platforms = [ system ]; };
      };
    in {
      packages.${system} = { default = package; taypeer = package; };
      apps.${system}.default = { type = "app"; program = "${package}/bin/taypeer"; };
      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = [ rust.cargo rust.rustc rust.clippy rust.rustfmt pkgs.pkg-config pkgs.pnpm_10 ];
        buildInputs = libraries;
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath libraries;
        FONTCONFIG_FILE = fontsConf;
      };
    };
}
