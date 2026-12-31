# Trillion3D Desktop — help

This folder holds the technical documentation of the engine that the application's help
space shows. It is kept by language: one folder per language, each holding the same pages.

| Folder | Language | State |
|--------|----------|-------|
| [`en/`](en/README.md) | English | the reference: every page is written here first |
| `<code>/` | any other language, named by its ISO 639-1 code (`fr/`, `de/`, `ja/`…) | reserved: translated later, from the English pages, with the same file names |

## Rules for a language folder

- The folder holds the same sections and the same file names as `en/`. A page that is not
  translated yet is missing, never copied in English.
- A translation follows the English page of the same name. When the two differ, the English
  page is right.
- Names of commands, settings, error codes and code paths are never translated: they are the
  names the engine uses.
- The index of the language (`<code>/README.md`) lists its pages in the order of `en/README.md`.

## What belongs here

- What each part of the engine does and why, its concepts, how to use it and drive it
  (commands, settings, error codes), what it guarantees about speed, and its limits.
- Pages written from the merged code, with the path of the code at the end of each page.

Everything else under `docs/` is development documentation: rules, plan, studies, designs and
reports. It is written in French, it is temporary, and it will be removed once the work it
describes is done.

These pages describe the engine on their own terms. They never refer to other engines.
