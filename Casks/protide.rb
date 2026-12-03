cask "protide" do
  version "0.1.0-alpha.10"
  sha256 "cff12d26fc58f2283327948a69662131390620b4d43f7605f0ddc3fab3416996"

  url "https://github.com/dreygur/protide/releases/download/v#{version}/protide-v#{version}-macos-arm64.dmg"
  name "Protide"
  desc "Native API client for HTTP, GraphQL, WebSocket, gRPC, tRPC and Socket.IO"
  homepage "https://github.com/dreygur/protide"

  depends_on arch: :arm64
  depends_on macos: :monterey

  app "Protide.app"
  binary "#{appdir}/Protide.app/Contents/MacOS/protide"

  # The app is signed ad hoc, not with a Developer ID, so Gatekeeper would
  # refuse to open a downloaded copy. Clearing the quarantine flag lets it run.
  postflight_steps do
    run "/usr/bin/xattr", args: ["-dr", "com.apple.quarantine", "{{appdir}}/Protide.app"]
  end

  zap trash: "~/Library/Application Support/protide"
end
