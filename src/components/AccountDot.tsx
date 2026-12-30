import type { ProviderKey } from "../types";

/** Colours a Claude account can be marked in; past these they start again. */
const COLOURS = 4;

export function isClaude(provider: ProviderKey): boolean {
  return provider !== "codex";
}

/** Whether there is more than one Claude account on display to tell apart. */
export function severalAccounts(providers: Array<{ provider: ProviderKey }>): boolean {
  return providers.filter((each) => isClaude(each.provider)).length > 1;
}

/**
 * The colour a Claude account is marked in on every surface that names it. A computer with
 * one account has nothing to tell apart, so nothing is drawn.
 */
export function AccountDot({
  provider,
  providers,
}: {
  provider: ProviderKey;
  providers: Array<{ provider: ProviderKey }>;
}) {
  if (!severalAccounts(providers) || !isClaude(provider)) return null;
  const index = providers
    .filter((each) => isClaude(each.provider))
    .findIndex((each) => each.provider === provider);
  if (index < 0) return null;
  return (
    <i
      className="account-dot"
      style={{ background: `var(--account-${(index % COLOURS) + 1})` }}
      aria-hidden="true"
    />
  );
}
