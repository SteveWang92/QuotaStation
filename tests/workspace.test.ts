import { describe, expect, it } from "vitest";
import { emptySnapshot, quotaProviders, resolveProviderKey } from "../src/workspace";

describe("quotaProviders", () => {
  it("leaves out an account signed in only on another device and one switched off", () => {
    const here = emptySnapshot("claude", "Claude Personal", "PRS");
    const elsewhere = {
      ...emptySnapshot("claude:work", "Claude Work", "WRK"),
      remoteUsageOnly: true,
    };
    const off = { ...emptySnapshot("codex", "Codex", "CDX"), quotaDisabled: true };
    expect(quotaProviders([off, here, elsewhere])).toEqual([here]);
  });
});

describe("resolveProviderKey", () => {
  const codex = emptySnapshot("codex", "Codex", "CDX");
  const claude = emptySnapshot("claude", "Claude Code", "CLD");

  it("keeps a preferred provider that is still detected", () => {
    expect(resolveProviderKey([codex, claude], "claude")).toBe("claude");
  });

  it("falls back to the detected provider on a Claude-only machine", () => {
    expect(resolveProviderKey([claude], "codex")).toBe("claude");
  });

  it("returns no provider for an empty workspace", () => {
    expect(resolveProviderKey([], "codex")).toBeUndefined();
  });

  it("leaves the combined view when only one provider remains", () => {
    expect(resolveProviderKey([claude], "all")).toBe("claude");
  });

  it("keeps the combined view while more than one provider remains", () => {
    expect(resolveProviderKey([codex, claude], "all")).toBe("all");
  });
});
