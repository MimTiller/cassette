//! One translation table between RWND's permission bits and idea-chat's,
//! used both ways: writing a role, an overwrite or the baseline goes RWND →
//! idea-chat, reading what the caller may do comes back idea-chat → RWND.
//!
//! RWND's bits are `discord_server::permissions::Permissions` (the `u64`
//! wrapper with its `pub const` flags); idea-chat's are `chat_model::perms`'s
//! `Permission::bit` positions. The two lists differ, so a pair either maps
//! or has no counterpart. An unmapped RWND bit is dropped on write: a role
//! here can carry no power this server cannot enforce. An unmapped idea-chat
//! bit is never reported on read, and [`onto`] keeps it as it is on write: the
//! UI has no switch for it, so what is saved there says nothing about it.
//!
//! | RWND flag | idea-chat `Permission` | note |
//! | --- | --- | --- |
//! | VIEW_CHANNEL | ViewChannel | |
//! | SEND_MESSAGES | SendMessage | |
//! | ADD_REACTIONS | AddReaction | |
//! | ATTACH_FILES | AttachFile | |
//! | EMBED_LINKS | EmbedLink | |
//! | MENTION_EVERYONE | MentionEveryone | |
//! | MANAGE_MESSAGES (pin/unpin) | ManagePins | |
//! | CREATE_INVITE | ManageInvites | |
//! | KICK_MEMBERS | ManageMembers | |
//! | BAN_MEMBERS | BanMembers | |
//! | MODERATE_MEMBERS (timeout) | TimeoutMembers | |
//! | MANAGE_CHANNELS | ManageChannels | |
//! | MANAGE_ROLES | ManageRoles | |
//! | MANAGE_SERVER | ManageSpaceSettings | |
//! | ADMINISTRATOR | IsAdmin (tag) | tag: expands to everything on either side |
//! | CONNECT | VoiceConnect | |
//! | SPEAK | VoiceSpeak | |
//! | MANAGE_EXPRESSIONS | ManageExpressions | gates the Emoji and Stickers settings sections and the expression verbs |
//!
//! idea-chat permissions with no RWND flag: EditOwnMessage, DeleteOwnMessage,
//! DeleteOthersMessage, VoiceVideo, VoiceShareScreen, VoiceForceMute, VoiceMoveMember,
//! ManageChannelRoles (a channel's rules are left to the owner and to
//! administrators, who hold every permission).

use chat_model::perms::Permission;
use discord_server::permissions::Permissions;

/// `(RWND flag, idea-chat bit)` pairs — the one table, read both ways. The
/// idea-chat side is `Permission::bit`, so an idea-chat flag renamed upstream
/// moves here rather than silently drifting.
const PAIRS: [(Permissions, u64); 18] = [
    (Permissions::VIEW_CHANNEL, Permission::ViewChannel.bit()),
    (Permissions::SEND_MESSAGES, Permission::SendMessage.bit()),
    (Permissions::ADD_REACTIONS, Permission::AddReaction.bit()),
    (Permissions::ATTACH_FILES, Permission::AttachFile.bit()),
    (Permissions::EMBED_LINKS, Permission::EmbedLink.bit()),
    (Permissions::MENTION_EVERYONE, Permission::MentionEveryone.bit()),
    (Permissions::MANAGE_MESSAGES, Permission::ManagePins.bit()),
    (Permissions::CREATE_INVITE, Permission::ManageInvites.bit()),
    (Permissions::KICK_MEMBERS, Permission::ManageMembers.bit()),
    (Permissions::BAN_MEMBERS, Permission::BanMembers.bit()),
    (Permissions::MODERATE_MEMBERS, Permission::TimeoutMembers.bit()),
    (Permissions::MANAGE_CHANNELS, Permission::ManageChannels.bit()),
    (Permissions::MANAGE_ROLES, Permission::ManageRoles.bit()),
    (Permissions::MANAGE_SERVER, Permission::ManageSpaceSettings.bit()),
    (Permissions::MANAGE_EXPRESSIONS, Permission::ManageExpressions.bit()),
    (Permissions::ADMINISTRATOR, Permission::IsAdmin.bit()),
    (Permissions::CONNECT, Permission::VoiceConnect.bit()),
    (Permissions::SPEAK, Permission::VoiceSpeak.bit()),
];

/// RWND's bitset → idea-chat's. Unmapped RWND bits drop out: a role, an
/// overwrite or the baseline this server stores can only carry a power it
/// knows how to enforce.
pub(crate) fn to_idea(permissions: Permissions) -> u64 {
    let held = Permissions(permissions.0).known();
    PAIRS.iter().fold(0u64, move |acc, (flag, bit)| {
        if held.contains(*flag) {
            acc | bit
        } else {
            acc
        }
    })
}

/// The idea-chat set for something that holds `held` (a role, the baseline,
/// one side of an overwrite) and is to have `permissions`.
pub(crate) fn onto(held: u64, permissions: Permissions) -> u64 {
    let mapped = PAIRS.iter().fold(0u64, |acc, (_, bit)| acc | bit);
    to_idea(permissions) | (held & !mapped)
}

/// idea-chat's bitset → RWND's. Unmapped idea-chat bits are never reported:
/// a power this server has no RWND flag for does not become a flag the UI
/// would draw.
pub(crate) fn to_rwnd(permissions: u64) -> Permissions {
    PAIRS.iter().fold(Permissions::NONE, move |acc, (flag, bit)| {
        if chat_model::perms::covers(permissions, *bit) {
            acc.union(*flag)
        } else {
            acc
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_model::perms::Permission;

    #[test]
    fn every_mapped_pair_round_trips_both_ways() {
        for (flag, bit) in PAIRS.iter() {
            assert_eq!(to_rwnd(to_idea(*flag)).contains(*flag), true);
            assert_eq!(chat_model::perms::covers(to_idea(to_rwnd(*bit)), *bit), true);
        }
    }

    #[test]
    fn manage_expressions_maps_both_ways() {
        // The expression bit: written to idea-chat's bit 24 and read back,
        // so the settings' Upload/Delete gate sees a role the chat server
        // can actually enforce.
        assert_eq!(to_idea(Permissions::MANAGE_EXPRESSIONS), Permission::ManageExpressions.bit());
        assert!(to_rwnd(Permission::ManageExpressions.bit()).contains(Permissions::MANAGE_EXPRESSIONS));
    }

    #[test]
    fn a_write_keeps_the_powers_that_have_no_flag() {
        // What a new space lets everyone do, in which own-message edits and
        // deletes, cameras and screen shares have no RWND flag.
        let held = chat_model::perms::DEFAULT_EVERYONE;
        let shown = to_rwnd(held);
        assert_ne!(to_idea(shown), held);
        assert_eq!(onto(held, shown), held);
        assert_eq!(onto(held, shown.union(Permissions::CREATE_INVITE)), held | Permission::ManageInvites.bit());
        assert_eq!(onto(held, shown.minus(Permissions::SEND_MESSAGES)), held & !Permission::SendMessage.bit());
        assert_eq!(onto(0, shown), to_idea(shown));
    }

    #[test]
    fn an_unmapped_idea_bit_is_never_reported_on_read() {
        // VoiceVideo has no RWND flag: reading a set that holds only it
        // answers no flags at all.
        assert_eq!(to_rwnd(Permission::VoiceVideo.bit()) == Permissions::NONE, true);
    }
}
