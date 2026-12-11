# ModForge plugin foundation

The desktop app stores plugins in its application data directory under `plugins/`.
Each plugin currently has one metadata file named `modforge-plugin.json`.
The Plugins page scans these folders and reports invalid manifests.

## Manifest version 1

```json
{
  "schemaVersion": 1,
  "id": "example.author-tool",
  "name": "Author Tool",
  "version": "0.1.0",
  "apiVersion": 1,
  "description": "Example ModForge extension",
  "enabled": true
}
```

`id` must be 3–100 ASCII letters, digits, dots, underscores, or hyphens. The
current catalog recognizes schema version 1 and API version 1. Unknown or
malformed manifests are shown as catalog issues instead of being silently
ignored.

## Extension points

The manifest and registry establish stable plugin identity and compatibility
checks. Planned host hooks are workspace panels, editor commands, and asset
import/export handlers. The current build only discovers plugin metadata; it
does not execute plugin code. Code loading should be added behind an explicit,
versioned host API with per-plugin permissions and isolation.
