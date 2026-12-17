// A manager's chat (Act 6, docs: SPEC §3), from src/ui/psycho/chat.rs. Empty until the chat lane
// fills it; nothing renders it yet.
import type { ChatModel } from "../model";

export function chat(_view: unknown, _m: ChatModel) {
  return <col key="chat" w="full" />;
}
