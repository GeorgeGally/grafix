// One log for everything the editor tells the person: refused actions,
// engine and GPU errors, and short confirmations. The toolbar shows the
// latest; the Messages list keeps the history.

export type MessageLevel = 'info' | 'error';
export type MessageSource = 'editor' | 'engine' | 'gpu';

export interface Message {
  id: number;
  level: MessageLevel;
  source: MessageSource;
  text: string;
  /** When it last happened, ms since the epoch. */
  at: number;
  /** How many times in a row it happened. */
  count: number;
}

const KEEP = 100;
const INFO_MS = 4000;

class MessageLog {
  /** Newest first. */
  list = $state<Message[]>([]);
  /** The message the toolbar shows now. */
  live = $state<Message | null>(null);
  /** Errors since the list was last opened. */
  unseen = $state(0);
  #next = 1;
  #timer: ReturnType<typeof setTimeout> | undefined;

  report(text: string, level: MessageLevel = 'info', source: MessageSource = 'editor') {
    // One wording: no "Error:" or "TypeError:" prefix from a stringified exception.
    text = text.trim().replace(/^(?:[A-Z]\w*Error|DOMException|Error):\s*/, '');
    if (!text) return;
    const top = this.list[0];
    let message: Message;
    if (top && top.text === text && top.level === level && top.source === source) {
      message = { ...top, at: Date.now(), count: top.count + 1 };
      this.list = [message, ...this.list.slice(1)];
    } else {
      message = { id: this.#next++, level, source, text, at: Date.now(), count: 1 };
      this.list = [message, ...this.list].slice(0, KEEP);
    }
    if (level === 'error') this.unseen++;
    this.live = message;
    clearTimeout(this.#timer);
    // Confirmations fade; errors stay until something replaces or clears them.
    if (level === 'info') this.#timer = setTimeout(() => { if (this.live?.id === message.id) this.live = null; }, INFO_MS);
  }

  /** Takes the live error down once its cause is fixed. */
  settle(source: MessageSource) {
    if (this.live?.level === 'error' && this.live.source === source) this.live = null;
  }

  seen() { this.unseen = 0; }

  clear() {
    this.list = [];
    this.live = null;
    this.unseen = 0;
  }
}

export const messages = new MessageLog();
