# Security

## Report a problem

Please report security problems **privately**, not as a public issue: open [Report a vulnerability](https://github.com/divya-abhishek/chitrak/security/advisories/new). Add the file or command that shows the problem, and your version (`chitrak --version`).

chitrak is a small project without a fixed answering time. Only the newest version gets fixes.

## What chitrak promises

Scenes, models, fonts, pictures and drawings may come from strangers or from AI assistants. So:

- **It runs no code from them.** Scripts and links inside SVG drawings are not followed.
- **A scene reads only its own folder**, and folders you allow with `--allow-dir`. Links that lead elsewhere are refused.
- **`chitrak mcp` reads and writes only inside `--root`.**
- **The start page and the preview** answer only on your own PC, and only to the page with the secret address.
- **It makes no connections to the internet.** Only the install command downloads something, and it checks the file before opening it.
- **Files that ask for too much** memory, or that are damaged, end with an error.

A way around any of these is a security problem. So is a file that makes chitrak run code or overwrite something you did not choose.

## What it does not promise

- A difficult scene can keep your PC busy for a long time. Stop it with Ctrl+C.
- The program is not signed. Compare the download with its `.sha256` file. That finds damaged files, but not a page that was taken over.
- An AI assistant that is connected to chitrak may do other things with its other tools.
