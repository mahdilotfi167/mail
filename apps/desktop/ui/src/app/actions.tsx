import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  type ReactNode,
} from 'react';

export type ActionContext = 'list' | 'reader' | 'composer' | 'agent' | 'dialog' | 'global';

export type ActionHandler = (event?: KeyboardEvent) => boolean | void | Promise<boolean | void>;

export interface ActionOptions {
  when?: ActionContext[];
  allowRepeat?: boolean;
  allowInTyping?: boolean;
}

interface Registration {
  id: string;
  handler: ActionHandler;
  contexts: ActionContext[];
  options: ActionOptions;
}

interface ActionContextValue {
  registerAction: (id: string, handler: ActionHandler, options?: ActionOptions) => () => void;
  runAction: (id: string, context?: ActionContext, event?: KeyboardEvent) => boolean;
  hasAction: (id: string, context?: ActionContext) => boolean;
}

const ActionsContext = createContext<ActionContextValue | null>(null);

export function ActionProvider({ children }: { children: ReactNode }) {
  const registrations = useRef(new Map<string, Registration[]>());

  const registerAction = useCallback(
    (id: string, handler: ActionHandler, options: ActionOptions = {}) => {
      const registration: Registration = {
        id,
        handler,
        contexts: options.when?.length ? options.when : ['global'],
        options,
      };
      const list = registrations.current.get(id) ?? [];
      list.push(registration);
      registrations.current.set(id, list);
      return () => {
        const current = registrations.current.get(id);
        if (!current) return;
        const index = current.indexOf(registration);
        if (index >= 0) current.splice(index, 1);
        if (current.length === 0) registrations.current.delete(id);
      };
    },
    [],
  );

  const find = useCallback((id: string, context: ActionContext) => {
    const list = registrations.current.get(id);
    if (!list?.length) return undefined;
    for (let index = list.length - 1; index >= 0; index -= 1) {
      const entry = list[index]!;
      if (entry.contexts.includes(context)) return entry;
    }
    for (let index = list.length - 1; index >= 0; index -= 1) {
      const entry = list[index]!;
      if (entry.contexts.includes('global')) return entry;
    }
    return undefined;
  }, []);

  const runAction = useCallback(
    (id: string, context: ActionContext = 'global', event?: KeyboardEvent) => {
      const entry = find(id, context);
      if (!entry) return false;
      const result = entry.handler(event);
      if (result instanceof Promise) return true;
      return result === undefined ? true : Boolean(result);
    },
    [find],
  );

  const hasAction = useCallback(
    (id: string, context: ActionContext = 'global') => Boolean(find(id, context)),
    [find],
  );

  const value = useMemo<ActionContextValue>(
    () => ({ registerAction, runAction, hasAction }),
    [registerAction, runAction, hasAction],
  );

  return <ActionsContext.Provider value={value}>{children}</ActionsContext.Provider>;
}

export function useActions(): ActionContextValue {
  const context = useContext(ActionsContext);
  if (!context) throw new Error('useActions must be used inside ActionProvider');
  return context;
}

export function useAction(id: string, handler: ActionHandler, options: ActionOptions = {}) {
  const { registerAction } = useActions();
  const handlerRef = useRef(handler);
  handlerRef.current = handler;
  const whenKey = (options.when ?? ['global']).join(',');
  const allowRepeat = Boolean(options.allowRepeat);
  const allowInTyping = Boolean(options.allowInTyping);

  useEffect(() => {
    return registerAction(
      id,
      (event) => handlerRef.current(event),
      { when: whenKey.split(',') as ActionContext[], allowRepeat, allowInTyping },
    );
  }, [id, whenKey, allowRepeat, allowInTyping, registerAction]);
}

export function useRunAction() {
  const { runAction } = useActions();
  return runAction;
}
