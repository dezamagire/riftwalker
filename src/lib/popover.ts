import type { MouseEvent } from "react";
import { openPopover, type PopoverKind } from "./ipc.ts";

/** Click handler that opens `kind` under the clicked element. */
export const popoverButton =
	(kind: PopoverKind) => (event: MouseEvent<HTMLElement>) =>
		openPopover(kind, event.currentTarget);
