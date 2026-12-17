// The Tasks page (Act 6, board 32), from src/ui/psycho/taskboard.rs; on screen it is *Tasks*. Empty
// until the tasks lane fills it; nothing renders it yet.
import type { TaskboardModel } from "../model";

export function taskboard(_view: unknown, _m: TaskboardModel) {
  return <col key="taskboard" w="full" />;
}
