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
