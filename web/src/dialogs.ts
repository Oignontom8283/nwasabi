// Simple dialog boxes (confirmation, input, choice of checkboxes): a queue, displayed by DialogHost.

import { reactive } from "vue";

export interface Choice {
  id: string;
  label: string;
  hint?: string;
  checked?: boolean;
}

export interface DialogOptions {
  title?: string;
  accept?: string;
  /** Text of the cancel button (default "Cancel"). */
  cancel?: string;
  danger?: boolean;
}

type Answer = boolean | string | string[] | null;

export interface Dialog extends DialogOptions {
  kind: "confirm" | "prompt" | "choices" | "alert";
  message: string;
  value?: string;
  choices?: Choice[];
  id: number;
  resolve: (answer: Answer) => void;
}

export const dialogState = reactive<{ current: Dialog | null }>({ current: null });
const queue: Dialog[] = [];
let counter = 0;

function next(): void {
  dialogState.current = queue.shift() ?? null;
}

function open<T extends Answer>(spec: Omit<Dialog, "resolve" | "id">): Promise<T> {
  return new Promise((resolve) => {
    queue.push({ ...spec, resolve: resolve as (answer: Answer) => void, id: ++counter });
    if (!dialogState.current) next();
  });
}

export function closeDialog(value: Answer): void {
  const current = dialogState.current;
  if (!current) return;
  current.resolve(value);
  next();
}

/** Confirmation request: `true` if accepted. */
export const confirmDialog = (message: string, options: DialogOptions = {}) => open<boolean>({ kind: "confirm", message, ...options });

/** Text input: the text, or `null` if cancelled. */
export const promptDialog = (message: string, value = "", options: DialogOptions = {}) => open<string | null>({ kind: "prompt", message, value, ...options });

/** Choice among checkboxes: the list of checked identifiers, or `null`. */
export const choiceDialog = (message: string, choices: Choice[], options: DialogOptions = {}) => open<string[] | null>({ kind: "choices", message, choices, ...options });

/** A message to read. */
export const alertDialog = (message: string, options: DialogOptions = {}) => open<boolean>({ kind: "alert", message, ...options });
