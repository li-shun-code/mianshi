# DevNote Studio

Personal technical workspace for organizing software projects into structured documentation, architecture diagrams, and reusable career knowledge.

## Language

**Project**:
A top-level unit representing a software system or work initiative, containing a **Project Archive**, a tree of **Directories** and **Documents**, and optional links to a local source code path.
_Avoid_: Repo, workspace (when referring to a single project)

**Project Archive**:
Structured metadata for a **Project** (role, period, tech stack, summary, and highlights) used as the source when syncing into a resume or personal profile.
_Avoid_: Profile tab, metadata form

**Directory**:
A named folder inside a **Project** that organizes **Documents** and nested sub-**Directories** into a multi-level hierarchy, and can exist even when empty.
_Avoid_: Group, category, tag

**Document**:
A Markdown note inside a **Project** (either at the root level or inside a **Directory**) that may include diagrams and retains a history of **Snapshots**.
_Avoid_: Page, note, file (when distinguishing from local disk files)

**Snapshot**:
An immutable historical copy of a **Document**'s content captured automatically before an overwrite or AI modification so the change can be reversed.
_Avoid_: Backup, revision

**Change Batch**:
An atomic group of **Directory** and **Document** creations, updates, moves, or renames applied automatically by a single AI turn, which can be inspected and reverted together as one unit.
_Avoid_: Patch, diff, apply-queue
