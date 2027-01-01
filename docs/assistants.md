# AI assistants

An assistant such as Claude can write scenes, check them, and make the videos for you. It uses chitrak through MCP, a common way to give assistants tools.

> Tested with Claude Sonnet 5.6 in Claude Code on 1 January 2027: 20 tasks, such as a bar chart, a Hindi greeting and a turning 3D model.
> 19 were right on the first attempt. The last one showed a fault in chitrak; after it was fixed, a second run got all 20 right.
> Claude Desktop and other assistants have not been tested.

## What it may do

- It reads and writes **only in the one folder you choose**.
- It does not replace videos or pictures that it did not make itself. If it changes a scene of yours, your version is kept as `name.before.scene`.
- chitrak itself sends nothing. But your assistant sees the scenes and small previews, and may send them to its maker, like everything you show it.

## Connect it

First make a folder for its work:

<!-- not tested here: makes a folder in your account -->
```powershell
mkdir "$HOME\Videos\assistant"
```

**Claude Code**, in PowerShell:

<!-- not tested here: changes the settings of Claude Code -->
```powershell
claude mcp add --transport stdio chitrak -- "$env:LOCALAPPDATA\Programs\chitrak\chitrak.exe" mcp --root "$HOME\Videos\assistant"
```

**Claude Desktop:** open Settings, **Developer**, **Edit Config**. Add this, with your own user name in place of `YOU`, then restart Claude:

<!-- not tested here: belongs to Claude Desktop -->
```json
{
  "mcpServers": {
    "chitrak": {
      "command": "C:\\Users\\YOU\\AppData\\Local\\Programs\\chitrak\\chitrak.exe",
      "args": ["mcp", "--root", "C:\\Users\\YOU\\Videos\\assistant"]
    }
  }
}
```

**Other assistants** that support MCP: the program is `chitrak.exe`, its arguments are `mcp --root` and your folder.

## Ask for a video

> Make a 6 second title for my café "Fresh Press", dark, with an orange line. Look at it before you finish.

Photos, logos, fonts and models that it should use belong in that folder.

## What it can use

| Tool | Does |
|---|---|
| `reference` | reads the scene language |
| `check` | saves a scene and finds mistakes |
| `render` | makes the video, and shows the assistant a small preview |
| `inspect` | lists files, and what is in them |

With each preview comes a report: words that are hard to read, overlap or leave the picture, and objects that the camera never sees. It finds many mistakes, but not all, so watch the video yourself before you use it.
