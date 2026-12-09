export interface ConfirmOptions {
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
}

interface ConfirmState extends Required<Omit<ConfirmOptions, "message">> {
  message: string;
  resolve: (value: boolean) => void;
}

export interface AlertLink {
  label: string;
  url: string;
}

interface AlertState {
  title: string;
  message: string;
  links?: AlertLink[];
  resolve: () => void;
}

class DialogStore {
  confirmState = $state<ConfirmState | null>(null);
  alertState = $state<AlertState | null>(null);

  confirm(options: ConfirmOptions): Promise<boolean> {
    return new Promise((resolve) => {
      this.confirmState = {
        title: options.title,
        message: options.message,
        confirmLabel: options.confirmLabel ?? "Confirm",
        cancelLabel: options.cancelLabel ?? "Cancel",
        danger: options.danger ?? false,
        resolve,
      };
    });
  }

  alert(title: string, message: string, links?: AlertLink[]): Promise<void> {
    return new Promise((resolve) => {
      this.alertState = { title, message, links, resolve };
    });
  }

  resolveConfirm(value: boolean) {
    const state = this.confirmState;
    this.confirmState = null;
    state?.resolve(value);
  }

  resolveAlert() {
    const state = this.alertState;
    this.alertState = null;
    state?.resolve();
  }
}

export const dialogs = new DialogStore();
