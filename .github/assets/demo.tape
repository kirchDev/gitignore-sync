# The README's demo, rendered with VHS (https://github.com/charmbracelet/vhs).
#
# Regenerate it, with Docker only:
#   pnpm build
#   docker build --pull --no-cache -f .github/assets/vhs.Dockerfile -t gitignore-sync-vhs .
#   docker run --rm --user "$(id -u):$(id -g)" --cap-drop=ALL --security-opt no-new-privileges:true \
#     -v "$PWD:/vhs" gitignore-sync-vhs .github/assets/demo.tape
#
# Edit this file and render again. Never edit the GIF. The landing page of
# gitignore-sync.dev plays the same session, see apps/www/app/app.config.ts.

Output .github/assets/demo.gif

Set Shell "bash"
Set FontSize 20
Set Width 800
Set Height 470
Set Padding 24
Set Framerate 24
Set Theme "Catppuccin Mocha"
Set TypingSpeed 55ms

# A small Nuxt repository, outside the checkout.
Hide
Type "mkdir -p /tmp/web-shop/.git && cd /tmp/web-shop && echo '{}' > package.json && touch nuxt.config.ts"
Enter
Type "export PATH=/vhs/target/release:$PATH GITIGNORE_SYNC_NO_UPDATE_CHECK=1 PS1='\[\e[2m\]~/web-shop $\[\e[22m\] '"
Enter
Type "clear"
Enter
Sleep 500ms
Show

Sleep 600ms
Type "gitignore-sync init"
Sleep 400ms
Enter
Sleep 1.8s
Type "y"
Sleep 2.2s
Enter
Sleep 1.8s

Type "gitignore-sync add vscode"
Sleep 400ms
Enter
Sleep 1.6s

Type "gitignore-sync check"
Sleep 400ms
Enter
Sleep 4s
