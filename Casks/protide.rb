cask "protide" do
  os macos: "macos-arm64.dmg", linux: "x86_64-linux.tar.gz"

  version "0.1.0-rc.1"
  sha256 arm:          "d5a0ce5894531e73e8ea749b83ccdb0dc8c3bb4476fd8d73adcfa94de6b581dd",
         x86_64_linux: "3c673100ff215fc5d00fef9bf45385fafb038aceb71776c28baf61565024be80"

  on_macos do
    depends_on arch: :arm64
    depends_on macos: :monterey

    app "Protide.app"
    binary "#{appdir}/Protide.app/Contents/MacOS/protide"

    # The app is signed ad hoc, not with a Developer ID, so Gatekeeper would
    # refuse to open a downloaded copy. Clearing the quarantine flag lets it run.
    postflight_steps do
      run "/usr/bin/xattr", args: ["-dr", "com.apple.quarantine", "{{appdir}}/Protide.app"]
    end
  end
  on_linux do
    depends_on arch: :x86_64

    binary "protide-v#{version}-x86_64-linux/protide"

    # Menu entry and icon for the launcher. Exec points at the brew prefix
    # because a launcher does not inherit the shell's PATH.
    postflight_steps do
      mkdir_p ".local/share/applications", base: :home
      mkdir_p ".local/share/icons/hicolor/256x256/apps", base: :home
      copy "protide-v{{version}}-x86_64-linux/assets/protide-logo.png",
           ".local/share/icons/hicolor/256x256/apps/protide.png", target_base: :home
      copy "protide-v{{version}}-x86_64-linux/protide.desktop",
           ".local/share/applications/protide.desktop", target_base: :home
      inreplace ".local/share/applications/protide.desktop", "Exec=protide",
                "Exec={{HOMEBREW_PREFIX}}/bin/protide", base: :home
    end

    uninstall_postflight_steps do
      remove [".local/share/applications/protide.desktop",
              ".local/share/icons/hicolor/256x256/apps/protide.png"], base: :home
    end
  end

  url "https://github.com/dreygur/protide/releases/download/v#{version}/protide-v#{version}-#{os}"
  name "Protide"
  desc "Native API client for HTTP, GraphQL, WebSocket, gRPC, tRPC and Socket.IO"
  homepage "https://github.com/dreygur/protide"

  zap trash: [
    "~/.config/protide",
    "~/Library/Application Support/protide",
  ]
end
