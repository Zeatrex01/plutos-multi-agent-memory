"""Exercise scoped MCP methods without contacting a provider."""
import json
import os
import subprocess
import tempfile
import unittest


@unittest.skipUnless(os.environ.get("RESEARCH_BIN"), "Set RESEARCH_BIN")
class Protocol(unittest.TestCase):
    def exchange(self, root, online, calls):
        command = [os.environ["RESEARCH_BIN"], "mcp", root]
        if online:
            command.append("--online")
        messages = [("initialize", {"protocolVersion": "2025-06-18"}), ("tools/list", {})]
        messages.extend(("tools/call", {"name": "research_" + name, "arguments": args})
                        for name, args in calls)
        data = "".join(json.dumps({"jsonrpc": "2.0", "id": i, "method": m, "params": p})
                       + "\n" for i, (m, p) in enumerate(messages, start=1))
        env = os.environ.copy()
        env.pop("PLUTOS_CONTEXT_BIN", None)
        raw = subprocess.check_output(command, env=env, timeout=15, input=data.encode())
        rows = [json.loads(line)["result"] for line in raw.splitlines()]
        self.assertEqual(len(rows), len(messages))
        methods = {tool["name"] for tool in rows[1]["tools"]}
        if not online:
            self.assertEqual(methods, {"research_recall", "research_read", "research_compare"})
        else:
            self.assertIn("research_capture", methods)
        for row in rows[2:]:
            self.assertFalse(row["isError"], row)
        return [json.loads(row["content"][0]["text"]) for row in rows[2:]]

    def test_capture_then_reopen_offline(self):
        with tempfile.TemporaryDirectory() as root:
            phrase = "Wing angle"
            observations = []
            for i in range(2):
                quote = f"{phrase} is {i + 10} degrees"
                record, = self.exchange(root, True, [("capture", {
                    "url": f"https://data.example/{i}", "title": "Flight",
                    "text": quote + ". " + "A public example about flight. " * 4,
                })])
                observations.append(dict(topicId=record["topicId"], sourceId=record["sourceId"],
                                         quote=quote, value=str(i + 10)))
            hits, comparison = self.exchange(root, False, [
                ("recall", {"query": phrase}),
                ("compare", dict(subject="Flight", property=phrase, observations=observations)),
            ])
            self.assertEqual(hits["total"], 2)
            self.assertEqual(comparison["conflictingScopes"], [""])
