# Required GitHub security settings

These repository-level controls must stay enabled on the upstream repository
`ThinkLikeAFounder/pulsartrack`. They are configured in GitHub, rather than in
the source tree, so only a repository administrator can apply them.

## Dependabot security updates

In **Settings → Code security and analysis**, enable **Dependabot security
updates**. This is separate from the scheduled version-update configuration in
[`.github/dependabot.yml`](dependabot.yml). The setting opens pull requests for
known vulnerable dependencies as soon as GitHub's advisory database identifies
one.

## Secret scanning and push protection

In the same settings page, enable both **Secret scanning** and **Push
protection**. Keep **Non-provider patterns** enabled when the repository plan
offers it. Secret scanning detects credentials that reach the repository, while
push protection blocks a contributor's push before a detected secret is
committed.

## Verification

An administrator can verify the state with:

```bash
gh api repos/ThinkLikeAFounder/pulsartrack --jq '.security_and_analysis'
```

The result should report `enabled` for `dependabot_security_updates`,
`secret_scanning`, and `secret_scanning_push_protection`.

After enabling the settings, rerun the command and record the result in the
pull request for issues #1438 and #1439. No token, key, or security-setting
value belongs in this repository.

The scheduled workflow reads the settings with a secret named
`SECURITY_SETTINGS_TOKEN`. An administrator must create that secret with a
token that can read repository security settings. The workflow fails clearly
when the secret is absent instead of reporting a misleading disabled state.
