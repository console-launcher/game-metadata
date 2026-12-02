// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package gamemeta

/** What decided the system of a file ([GameMeta.identify]). */
enum class IdentityReason(internal val key: String) {
    /** The file's own header proves it. */
    HEADER("header"),

    /** A folder in its path is named for the system. */
    FOLDER("folder"),

    /** Only one system uses the extension. */
    EXTENSION_UNIQUE("extension_unique"),

    /** Several systems use the extension and nothing else decides: see [SystemIdentity.candidates]. */
    AMBIGUOUS("ambiguous"),

    /** Not a game file of any system. */
    UNKNOWN("unknown"),
}

/** How sure [GameMeta.identify] is, weakest first. */
enum class IdentityConfidence { NONE, LOW, MEDIUM, HIGH }

/**
 * The system a game file belongs to, how sure that is and why.
 * [system] is the id a launcher keys the system by (`psx`, `ps2`, `xbox`, `3ds`, `gba`, `genesis`), null when the file is
 * ambiguous or not a game file; [candidates] lists the system ids that share its extension when it is ambiguous.
 */
data class SystemIdentity(
    val system: String?,
    val reason: IdentityReason,
    val confidence: IdentityConfidence,
    val candidates: List<String>,
)
