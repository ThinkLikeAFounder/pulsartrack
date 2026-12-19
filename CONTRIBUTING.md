# Contributing to PulsarTrack

Thank you for your interest in contributing to PulsarTrack! This guide will help you get started with the contribution process.

## Getting Started

### Finding an Issue to Work On

1. Browse the [Issues](https://github.com/ThinkLikeAFounder/pulsartrack/issues) page
2. Look for issues labeled `good first issue` or `help wanted`
3. Read the issue description carefully to understand the requirements
4. Comment on the issue to let maintainers know you'd like to work on it
5. Wait for confirmation from a maintainer before starting work

### Setting Up Your Development Environment

#### Prerequisites

- Rust (latest stable) with wasm32-unknown-unknown target
- Node.js 20.x or higher
- npm or yarn package manager
- Git

#### Clone the Repository

```bash
git clone https://github.com/ThinkLikeAFounder/pulsartrack.git
cd pulsartrack
```

#### Install Dependencies

**Contracts:**
```bash
cargo build --workspace
```

**Install Dependencies:**
```bash
# From the repository root — this links shared workspace packages
npm install
```

**Backend:**
```bash
cd backend
# Dependencies already installed via root workspace install above
```

**Frontend:**
```bash
cd frontend
# Dependencies already installed via root workspace install above
cp .env.example .env.local
```

## Development Workflow

### Branch Naming Conventions

Create a new branch from `main` using this naming pattern:

- `feat/short-description` - For new features
- `fix/short-description` - For bug fixes
- `docs/short-description` - For documentation changes
- `refactor/short-description` - For code refactoring
- `test/short-description` - For test additions or fixes

Example: `fix/wallet-connection-timeout`

### Making Changes

1. Create a new branch:
   ```bash
   git checkout -b fix/your-issue-description
   ```

2. Make your changes following our code style guidelines

3. Run tests locally before committing:
   ```bash
   # Format contracts (required — CI runs cargo fmt --all -- --check)
   cargo fmt --all

   # Test contracts
   cargo test --workspace
   
   # Test backend
   cd backend
   npm test
   
   # Test frontend
   cd frontend
   npm test
   npm run test:e2e
   ```

4. Commit your changes with a clear commit message:
   ```bash
   git add .
   git commit -m "fix: description of what was fixed"
   ```

### Signing Commits

The `main` branch requires cryptographically signed commits. Configure signing
before your first contribution:

#### SSH signing (recommended for GitHub users)

1. Use an existing SSH key or generate one:

   ```bash
   ssh-keygen -t ed25519 -C "your_email@example.com"
   ```

2. Add the public key (`~/.ssh/id_ed25519.pub`) to GitHub as a signing key.
3. Configure Git:

   ```bash
   git config --global gpg.format ssh
   git config --global user.signingkey ~/.ssh/id_ed25519.pub
   git config --global commit.gpgsign true
   ```

#### GPG signing

1. Generate a key if needed:

   ```bash
   gpg --full-generate-key
   ```

2. Find its key ID:

   ```bash
   gpg --list-secret-keys --keyid-format=long
   ```

3. Configure Git with the key ID:

   ```bash
   git config --global user.signingkey <KEY_ID>
   git config --global commit.gpgsign true
   ```

4. Add the public key to GitHub under **Settings > SSH and GPG keys**.

Verify a commit with `git verify-commit HEAD`. If GitHub reports an
"Unverified" commit, confirm that the signing key is associated with the email
address on your Git commits.

### Commit Message Guidelines

Follow the conventional commits format:

- `feat:` - A new feature
- `fix:` - A bug fix
- `docs:` - Documentation changes
- `test:` - Adding or updating tests
- `refactor:` - Code refactoring without changing functionality
- `chore:` - Maintenance tasks

Example: `fix: resolve wallet connection timeout issue`

## Running Tests Locally

### Contracts

```bash
# Build all contracts
cargo build --workspace

# Run all contract tests
cargo test --workspace

# Run tests for a specific contract
cargo test -p pulsar-campaign-orchestrator
```

> **Note:** Soroban test snapshots (`contracts/*/test_snapshots/`) are generated
> build artifacts and are git-ignored. Running `cargo test` may create or modify
> these files locally — this is expected and they should not be committed.

### Backend

```bash
cd backend

# Lint
npm run lint

# Type check
npm run typecheck

# Run tests
npm test

# Build
npm run build
```

### Frontend

```bash
cd frontend

# Type check
npm run typecheck

# Lint code
npm run lint

# Run unit tests
npm test

# Run E2E tests
npm run test:e2e

# Build
npm run build
```

## Pull Request Process

### Before Submitting

1. Ensure all tests pass locally
2. Update documentation if you've changed functionality
3. Make sure your branch is up to date with `main`:
   ```bash
   git fetch origin
   git rebase origin/main
   ```

### Submitting Your PR

1. Push your branch to your fork:
   ```bash
   git push origin your-branch-name
   ```

2. Go to the repository on GitHub and click "New Pull Request"

3. Fill out the PR template with:
   - Clear description of the changes
   - Reference to the issue number (e.g., "Closes #123")
   - Any relevant testing notes
   - An entry in [`CHANGELOG.md`](CHANGELOG.md) under `[Unreleased]` for user-facing changes or breaking changes (see [`VERSIONING.md`](VERSIONING.md) for versioning rules)

4. Submit the pull request

### CI-Gated Auto-Merge

This repository uses CI-gated auto-merge. Your PR must meet these requirements:

**Required Status Checks:**
- Contracts CI - All contract tests must pass
- Backend CI - Backend type check, build, and tests must pass
- Frontend CI - Frontend type check, lint, build, and tests must pass

E2E Tests run in CI, but are intentionally not a required status check because
they can be slow and flaky.

**Additional Requirements:**
- PR must be up to date with the `main` branch
- No merge conflicts

No human approval is currently required by branch protection. Once the three
required checks pass, the PR will be automatically merged. Dependabot dependency
PRs are excluded from auto-merge: a workflow disables auto-merge for them so a
maintainer must review and merge dependency updates manually.

### Troubleshooting CI Failures

If a required check fails for a reason unrelated to your change (a flaky test,
or a transient network/timeout error in CI):

1. Check the failed job's logs to confirm the failure is unrelated to your changes.
2. Contributors without write access cannot re-run workflows themselves. Comment
   on the pull request describing the failure and ask a maintainer to re-run it.
3. Maintainers can open the failed workflow run in the Actions tab and use
   **Re-run failed jobs** (or **Re-run all jobs**).
4. If the same unrelated failure happens again, mention it on the pull request
   so maintainers can track or investigate the flaky test.

Do not rewrite unrelated code or push empty commits solely to retrigger CI.

### After Your PR is Merged

1. Delete your local branch:
   ```bash
   git branch -d your-branch-name
   ```

2. Update your local main branch:
   ```bash
   git checkout main
   git pull origin main
   ```

## Code Style Guidelines

### Rust (Contracts)

- Follow standard Rust formatting with `rustfmt`
- Use meaningful variable and function names
- Add documentation comments for public APIs
- Run `cargo fmt --all` before committing to ensure all files pass the CI formatting check (`cargo fmt --all -- --check`)
- Run `cargo clippy` before committing

### TypeScript (Backend/Frontend)

- Follow the existing ESLint configuration
- Use TypeScript strict mode
- Prefer functional components in React
- Add JSDoc comments for complex functions

## Getting Help

If you have questions or need help:

1. Check existing issues and discussions
2. Ask in the issue you're working on
3. Create a new discussion in the GitHub Discussions section

## Code of Conduct

Please be respectful and professional in all interactions. We are building an inclusive community where everyone feels welcome to contribute.

Thank you for contributing to PulsarTrack!
