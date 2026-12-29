---
# TOOL.md template. Copy this file next to a tool as TOOL.md and replace every
# <placeholder>. Keep the frontmatter valid YAML; remove optional keys you don't use.

# --- Metadata ---
id: <tool-id>                    # kebab-case, same as the app directory, e.g. pdf-split
name: <Human-readable name>      # as shown on the start page, e.g. "Split PDF"
summary: <One sentence, what the tool does>
category: <text | file | image | pdf | data | encoding>
status: <stable | experimental | deprecated>
version: <tool version>          # e.g. 1.0.0
module:                          # WASM module(s) doing the work (see apps/sdk/catalog.js)
  - name: <module>               # e.g. pdf
    version: <module version>    # e.g. 0.4.0
    operations: [<operation>]    # e.g. [split, splitEvery]
hosts:                           # where the tool is available; remove entries that don't apply
  web: /<tool-id>/               # browser app path
  cli: toolkit <module> <subcommand>
  mcp: [<mcp_tool_name>]         # MCP tool names, e.g. [file_hash]
inputs:
  - <input type and format, e.g. "PDF file (application/pdf)">
outputs:
  - <output type and format, e.g. "one PDF file per range">
limits:
  - <limit, e.g. "16 MiB input file">
license: <SPDX id, e.g. MIT>
updated: <YYYY-MM-DD>

# --- Keywords (search and discovery) ---
keywords:
  - <keyword>
  - <keyword>

# --- Description ---
description: >-
  <Two to four sentences: what the tool does, for whom, and the main options.
  Plain language, no marketing.>

# --- Offline usage ---
offline:
  supported: <true | false>      # works without a network connection after the first load
  notes: >-
    <What must be loaded once (page, WASM module) and what keeps working offline,
    e.g. "The page and its module are cached after the first run; no further requests.">

# --- On-device only ---
on-device-only: <true | false>   # true: data never leaves the device (no uploads, no third-party requests)
privacy:
  network-requests: <none | list of requests and why>
  data-stored: <none | what is kept (e.g. settings in localStorage) and where>
---

# <Human-readable name>

<One-paragraph overview: what the tool does and when to use it.>

## Quick start

1. <First step, e.g. "Open `/<tool-id>/` and drop a file onto the page.">
2. <Second step>
3. <Third step, e.g. "Click **Download** to save the result.">

## Inputs

| Input | Format | Required | Notes |
|---|---|---|---|
| <name> | <format> | <yes/no> | <constraints, defaults> |

## Options

| Option | Values | Default | Effect |
|---|---|---|---|
| <option> | <allowed values> | <default> | <what it changes> |

## Output

<What the tool produces, file names, formats, and how to copy or download it.>

## Usage

### In the browser

<Step-by-step usage of the web app, including sample input, cancelling a running job,
and copying/downloading the result.>

### Command line

```sh
toolkit <module> <subcommand> [options] <input>
```

<Arguments, options and exit codes specific to this tool (see docs/API.md).>

### MCP

<MCP tool name(s), arguments and result shape (see docs/MCP.md), or "Not available".>

```json
{ "name": "<mcp_tool_name>", "arguments": { "<arg>": "<value>" } }
```

## Examples

### <Example title>

<Input, chosen options, and the expected result.>

## Limits

- <Size, count and format limits, and what happens when one is exceeded.>

## Errors

| Error | Cause | What to do |
|---|---|---|
| <code or message> | <cause> | <fix> |

## Privacy and offline use

<How the tool processes data on the device, what (if anything) is requested from the network,
and how it behaves without a connection. Must match the `offline` and `on-device-only` frontmatter.>

## Known limitations

- <Unsupported features, edge cases, or behaviour that may surprise users.>

## See also

- <Related tools, e.g. [Merge PDFs](../pdf-merge/TOOL.md)>
- [API reference](<relative path to docs/API.md>)
