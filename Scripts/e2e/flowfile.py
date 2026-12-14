"""The step-file reader of the cdesk flows (Scripts/e2e/flows), used by Scripts/e2e/cli_flow.py.

A step file is JSON, or the small YAML subset parse_flow understands: `key: scalar|[list]|{map}` lines, comments, and a `steps:` list of
`- verb: scalar|{map}` lines, with more keys of the same step indented by four spaces.
"""
import json
import pathlib
import re


def _scalar(text):
    text = text.strip()
    if text.startswith("{") and text.endswith("}"):
        out = {}
        for part in _split_top(text[1:-1]):
            key, _, value = part.partition(":")
            out[str(_scalar(key))] = _scalar(value)
        return out
    if text.startswith("[") and text.endswith("]"):
        return [_scalar(part) for part in _split_top(text[1:-1])]
    if len(text) >= 2 and text[0] == text[-1] and text[0] in "'\"":
        return text[1:-1]
    if re.fullmatch(r"-?\d+(\.\d+)?", text):
        return float(text) if "." in text else int(text)
    return {"true": True, "false": False}.get(text, text)


def _split_top(text):
    parts, depth, current, quote = [], 0, "", None
    for char in text:
        if quote:
            current += char
            quote = None if char == quote else quote
        elif char in "'\"":
            quote = char
            current += char
        elif char in "{[":
            depth += 1
            current += char
        elif char in "}]":
            depth -= 1
            current += char
        elif char == "," and depth == 0:
            parts.append(current)
            current = ""
        else:
            current += char
    if current.strip():
        parts.append(current)
    return parts


def parse_flow(text):
    """JSON, or YAML limited to: `key: scalar|[list]|{map}` lines, comments, and a `steps:` list of `- verb: scalar|{map}` lines."""
    if text.lstrip().startswith("{"):
        return json.loads(text)
    flow, steps, in_steps = {}, [], False
    for raw in text.splitlines():
        line = re.sub(r"(^|\s)#.*$", "", raw).rstrip()
        if not line.strip():
            continue
        if line.startswith("steps:"):
            in_steps = True
            continue
        if in_steps and line.lstrip().startswith("- "):
            verb, _, value = line.lstrip()[2:].partition(":")
            steps.append({verb.strip(): _scalar(value) if value.strip() else True})
        elif in_steps and steps and line.startswith("    "):   # more keys of the same step (the cdesk flows)
            key, _, value = line.strip().partition(":")
            steps[-1][key.strip()] = _scalar(value)
        elif not line.startswith(" "):
            key, _, value = line.partition(":")
            flow[key.strip()] = _scalar(value)
            in_steps = False
    flow["steps"] = steps
    return flow


def load_flow(path):
    flow = parse_flow(pathlib.Path(path).read_text())
    flow.setdefault("name", pathlib.Path(path).stem)
    return flow
