import { useMemo, useState } from 'react';
import { CheckSquare, ChevronDown, ChevronRight, Link2, ListChecks, Plus } from 'lucide-react';
import type { Task } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { navigate } from '@/router';
import { useTasks, useTaskActions } from '@/data/hooks';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { EmptyState } from '@/components/states/empty-state';

type Group = { key: string; label: string; tasks: Task[] };

export function TasksView() {
  const { t, date } = useI18n();
  const query = useTasks();
  const actions = useTaskActions();
  const [quick, setQuick] = useState('');
  const [showCompleted, setShowCompleted] = useState(false);
  const tasks = query.data?.tasks ?? [];

  const groups = useMemo<Group[]>(() => {
    const now = new Date();
    const endToday = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 23, 59, 59);
    const endWeek = new Date(endToday.getTime() + 7 * 86_400_000);
    const buckets: Group[] = [
      { key: 'overdue', label: t('Overdue'), tasks: [] },
      { key: 'today', label: t('Today'), tasks: [] },
      { key: 'week', label: t('This week'), tasks: [] },
      { key: 'later', label: t('Later'), tasks: [] },
      { key: 'none', label: t('No date'), tasks: [] },
    ];
    for (const task of tasks) {
      if (task.done) continue;
      if (!task.due) buckets[4]!.tasks.push(task);
      else {
        const due = new Date(task.due);
        if (due < now) buckets[0]!.tasks.push(task);
        else if (due <= endToday) buckets[1]!.tasks.push(task);
        else if (due <= endWeek) buckets[2]!.tasks.push(task);
        else buckets[3]!.tasks.push(task);
      }
    }
    return buckets.filter((group) => group.tasks.length > 0);
  }, [tasks, t]);

  const completed = tasks.filter((task) => task.done);

  const add = async () => {
    if (!quick.trim()) return;
    await actions.save.mutateAsync({ title: quick.trim(), done: false });
    setQuick('');
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-surface-default-primary">
      <header className="flex h-14 shrink-0 items-center gap-2 border-b border-border-default-secondary px-6">
        <ListChecks className="size-5 text-content-brand-primary" />
        <h1 className="text-lg font-medium">{t('Tasks')}</h1>
        <span className="text-sm text-content-default-secondary">{tasks.filter((task) => !task.done).length}</span>
      </header>
      <div className="mx-auto min-h-0 w-full max-w-[760px] flex-1 overflow-y-auto px-6 py-4">
        <div className="mb-5 flex items-center gap-2">
          <Input value={quick} onChange={(event) => setQuick(event.target.value)} onKeyDown={(event) => { if (event.key === 'Enter') void add(); }} placeholder={t('Quick add a task')} />
          <Button variant="primary" onClick={() => void add()} disabled={!quick.trim()}><Plus className="size-4" /> {t('Add task')}</Button>
        </div>
        {groups.length === 0 ? <EmptyState icon={<CheckSquare />} title={t('No tasks')} /> : null}
        {groups.map((group) => (
          <section key={group.key} className="mb-4">
            <h2 className="mb-1 flex items-center gap-2 px-1 text-xs font-medium text-content-default-secondary">
              {group.label}
              <span className="text-content-default-tertiary">{group.tasks.length}</span>
            </h2>
            <div className="divide-y divide-border-default-secondary rounded-xl border border-border-default-secondary">
              {group.tasks.map((task) => <TaskRow key={task.id} task={task} onToggle={(done) => void actions.toggle.mutateAsync({ id: task.id, done })} />)}
            </div>
          </section>
        ))}
        {completed.length > 0 ? (
          <section>
            <button type="button" onClick={() => setShowCompleted((current) => !current)} className="mb-1 flex items-center gap-1 px-1 text-xs font-medium text-content-default-secondary">
              {showCompleted ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />} {t('Completed')} <span className="text-content-default-tertiary">{completed.length}</span>
            </button>
            {showCompleted ? (
              <div className="divide-y divide-border-default-secondary rounded-xl border border-border-default-secondary opacity-70">
                {completed.map((task) => <TaskRow key={task.id} task={task} onToggle={(done) => void actions.toggle.mutateAsync({ id: task.id, done })} />)}
              </div>
            ) : null}
          </section>
        ) : null}
      </div>
    </div>
  );
}

function TaskRow({ task, onToggle }: { task: Task; onToggle: (done: boolean) => void }) {
  const { t, date } = useI18n();
  return (
    <div className="flex min-h-10 items-center gap-2 px-3 py-1.5 hover:bg-surface-hover">
      <Checkbox checked={task.done} onCheckedChange={(value) => onToggle(Boolean(value))} aria-label={task.title} />
      <span className={cn('min-w-0 flex-1 text-sm', task.done && 'line-through text-content-default-secondary')}>{task.title}</span>
      {task.due ? <span className="shrink-0 text-xs text-content-default-secondary">{date(task.due, { month: 'short', day: 'numeric' })}</span> : null}
      {task.sourceMessageId ? (
        <button type="button" aria-label={t('Created from a mail')} onClick={() => navigate('/mail/f-inbox')} className="flex size-6 items-center justify-center rounded-md text-content-default-secondary hover:bg-surface-default-secondary">
          <Link2 className="size-3.5" />
        </button>
      ) : null}
    </div>
  );
}
