import React, { useEffect, useState } from "react";
import {
  Bell,
  CalendarClock,
  CheckCheck,
  CheckCircle2,
  Loader2,
  Play,
  Plus,
  RefreshCw,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import {
  api,
  extractErrorMessage,
  newClientOpId,
  sendDesktopNotification,
} from "../../lib/api";
import { formatDate, formatDateTime } from "../../lib/format";
import type {
  FilterRuleGroup,
  MaintenanceScheduleDto,
  MaintenanceTaskDto,
} from "../../types/models";
import { createEmptyRuleGroup, RuleBuilder } from "../assets/RuleBuilder";
import { Modal } from "../common/Modal";
import { StatusBadge } from "../common/StatusBadge";

export const MaintenanceView: React.FC = () => {
  const {
    sites,
    users,
    calibers,
    manufacturers,
    currentUser,
    notifications,
    markNotificationRead,
    refreshNotifications,
    openAssetDrawer,
    dataRevision,
    bumpDataRevision,
    addToast,
  } = useApp();

  const [tab, setTab] = useState<"tasks" | "schedules" | "inbox">("tasks");
  const [schedules, setSchedules] = useState<MaintenanceScheduleDto[]>([]);
  const [tasks, setTasks] = useState<MaintenanceTaskDto[]>([]);
  const [taskStatusFilter, setTaskStatusFilter] = useState("");
  const [loading, setLoading] = useState(true);
  const [evaluating, setEvaluating] = useState(false);

  // Create Schedule Modal
  const [createOpen, setCreateOpen] = useState(false);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [instructions, setInstructions] = useState("");
  const [triggerType, setTriggerType] = useState<
    "calendar" | "round_count" | "checkout_return" | "one_time"
  >("calendar");
  const [intervalDays, setIntervalDays] = useState("90");
  const [intervalRounds, setIntervalRounds] = useState("1000");
  const [dueDate, setDueDate] = useState("");
  const [assignedUserId, setAssignedUserId] = useState(currentUser?.id ?? users[0]?.id ?? "");
  const [filterAst, setFilterAst] = useState<FilterRuleGroup>(createEmptyRuleGroup());
  const [savingSchedule, setSavingSchedule] = useState(false);

  // Complete Task Modal
  const [completingTask, setCompletingTask] = useState<MaintenanceTaskDto | null>(null);
  const [completionNotes, setCompletionNotes] = useState("");
  const [submittingTask, setSubmittingTask] = useState(false);

  const loadAll = async () => {
    setLoading(true);
    try {
      const [scheds, tks] = await Promise.all([
        api.listMaintenanceSchedules(),
        api.listMaintenanceTasks(null, taskStatusFilter || null),
      ]);
      setSchedules(scheds);
      setTasks(tks);
    } catch (err) {
      addToast("error", "Could not load maintenance data", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadAll();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [taskStatusFilter, dataRevision]);

  const handleEvaluate = async () => {
    setEvaluating(true);
    try {
      const count = await api.evaluateMaintenanceSchedules();
      await Promise.all([loadAll(), refreshNotifications()]);
      bumpDataRevision();
      addToast(
        "success",
        "Schedules Evaluated",
        `Generated ${count} new maintenance task${count === 1 ? "" : "s"} across matching assets.`
      );
      if (count > 0) {
        void sendDesktopNotification(
          "Armory Tracker Maintenance",
          `${count} new maintenance task${count === 1 ? " is" : "s are"} now due.`
        );
      }
    } catch (err) {
      addToast("error", "Evaluation Failed", extractErrorMessage(err));
    } finally {
      setEvaluating(false);
    }
  };

  const handleCreateSchedule = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim() || !instructions.trim() || !assignedUserId) {
      addToast("warning", "Missing Details", "Provide schedule name, instructions, and assignee.");
      return;
    }
    setSavingSchedule(true);
    try {
      await api.createMaintenanceSchedule({
        client_op_id: newClientOpId(),
        name: name.trim(),
        description: description.trim() || null,
        task_instructions: instructions.trim(),
        filter_rule_json: filterAst,
        trigger_type: triggerType,
        interval_days: triggerType === "calendar" ? Number(intervalDays) || 90 : null,
        interval_rounds: triggerType === "round_count" ? Number(intervalRounds) || 1000 : null,
        assigned_user_id: assignedUserId,
        due_date: triggerType === "one_time" && dueDate ? `${dueDate}T17:00:00Z` : null,
      });
      addToast(
        "success",
        "Maintenance Schedule Created",
        `Rule-based schedule "${name.trim()}" is now active.`
      );
      setCreateOpen(false);
      setName("");
      setDescription("");
      setInstructions("");
      await loadAll();
    } catch (err) {
      addToast("error", "Could not create schedule", extractErrorMessage(err));
    } finally {
      setSavingSchedule(false);
    }
  };

  const handleCompleteTask = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!completingTask || !completionNotes.trim()) return;
    setSubmittingTask(true);
    try {
      await api.completeMaintenanceTask(
        newClientOpId(),
        completingTask.id,
        completionNotes.trim()
      );
      addToast("success", "Maintenance Task Completed", `${completingTask.asset_tag} marked complete.`);
      setCompletingTask(null);
      setCompletionNotes("");
      bumpDataRevision();
      await loadAll();
    } catch (err) {
      addToast("error", "Could not complete task", extractErrorMessage(err));
    } finally {
      setSubmittingTask(false);
    }
  };

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Rule-Based Maintenance &amp; Notification Inbox
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Schedule inspections &amp; cleaning using visual multi-property rules (e.g. "All rifles &gt; 9&quot; across Sites A &amp; B") with Windows 11 desktop alerts.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={evaluating}
            onClick={handleEvaluate}
            className="btn-gold"
          >
            {evaluating ? <Loader2 className="h-4 w-4 animate-spin" /> : <Play className="h-4 w-4" />}
            Run Rule Evaluation Now
          </button>
          <button
            type="button"
            onClick={() => {
              setAssignedUserId(currentUser?.id ?? users[0]?.id ?? "");
              setCreateOpen(true);
            }}
            className="btn-primary"
          >
            <Plus className="h-4 w-4" />
            New Maintenance Rule
          </button>
        </div>
      </div>

      {/* Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 dark:border-slate-800">
        <div className="flex gap-1">
          {[
            { id: "tasks" as const, label: `Maintenance Tasks (${tasks.length})` },
            { id: "schedules" as const, label: `Active Rule Schedules (${schedules.length})` },
            {
              id: "inbox" as const,
              label: `Notification Inbox (${notifications.filter((n) => !n.read).length} Unread)`,
            },
          ].map((t) => (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className={`border-b-2 px-4 py-2.5 text-sm font-semibold transition ${
                tab === t.id
                  ? "border-mo-navy text-mo-navy dark:border-mo-gold dark:text-teal-300"
                  : "border-transparent text-slate-500 hover:text-slate-800 dark:text-slate-400"
              }`}
            >
              {t.label}
            </button>
          ))}
        </div>

        <div className="flex items-center gap-2 pb-2">
          {tab === "tasks" && (
            <select
              className="input-field w-44 py-1.5 text-xs"
              value={taskStatusFilter}
              onChange={(e) => setTaskStatusFilter(e.target.value)}
            >
              <option value="">All Task Statuses</option>
              <option value="pending">Pending</option>
              <option value="overdue">Overdue</option>
              <option value="completed">Completed</option>
            </select>
          )}
          <button type="button" onClick={loadAll} className="btn-secondary btn-sm">
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          </button>
        </div>
      </div>

      {/* TASKS TAB */}
      {tab === "tasks" && (
        <div className="card overflow-hidden">
          <div className="overflow-x-auto">
            <table className="min-w-full divide-y divide-slate-200 text-xs dark:divide-slate-800">
              <thead className="bg-slate-50 dark:bg-slate-800/50">
                <tr>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Status &amp; Due</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Asset</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Schedule &amp; Instructions</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Assigned To</th>
                  <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Action</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                {loading ? (
                  <tr>
                    <td colSpan={5} className="py-10 text-center text-slate-500">
                      <Loader2 className="mx-auto h-5 w-5 animate-spin" />
                    </td>
                  </tr>
                ) : tasks.length === 0 ? (
                  <tr>
                    <td colSpan={5} className="py-10 text-center text-slate-500">
                      No maintenance tasks in queue. Click "Run Rule Evaluation Now" to check schedules.
                    </td>
                  </tr>
                ) : (
                  tasks.map((tk) => (
                    <tr key={tk.id} className="hover:bg-slate-50 dark:hover:bg-slate-800/40">
                      <td className="whitespace-nowrap px-4 py-3">
                        <StatusBadge status={tk.status} />
                        <div className="mt-1 text-xs font-semibold text-slate-600 dark:text-slate-400">
                          Due: {formatDate(tk.due_at)}
                        </div>
                      </td>
                      <td className="px-4 py-3">
                        <button
                          type="button"
                          onClick={() => openAssetDrawer(tk.asset_id, "bom")}
                          className="font-mono font-semibold text-mo-navy hover:underline dark:text-teal-300"
                        >
                          {tk.asset_tag}
                        </button>
                        <div className="text-xs text-slate-500">
                          {tk.asset_model} ({tk.serial_number}) • {tk.site_name}
                        </div>
                      </td>
                      <td className="max-w-md px-4 py-3">
                        <div className="font-semibold text-slate-900 dark:text-white">
                          {tk.schedule_name}
                        </div>
                        <div className="text-xs text-slate-600 dark:text-slate-300">
                          {tk.task_instructions}
                        </div>
                        {tk.completion_notes && (
                          <div className="mt-1 text-xs text-emerald-700 dark:text-emerald-400">
                            Completed by {tk.completed_by_name}: {tk.completion_notes}
                          </div>
                        )}
                      </td>
                      <td className="px-4 py-3 font-semibold text-slate-700 dark:text-slate-200">
                        {tk.assigned_user_name}
                      </td>
                      <td className="px-4 py-3 text-right">
                        {tk.status !== "completed" ? (
                          <button
                            type="button"
                            onClick={() => {
                              setCompletingTask(tk);
                              setCompletionNotes("");
                            }}
                            className="btn-primary btn-sm"
                          >
                            <CheckCircle2 className="h-3.5 w-3.5" />
                            Complete
                          </button>
                        ) : (
                          <span className="text-xs text-slate-400">
                            {formatDate(tk.completed_at)}
                          </span>
                        )}
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* SCHEDULES TAB */}
      {tab === "schedules" && (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          {schedules.length === 0 ? (
            <div className="card col-span-2 p-10 text-center text-xs text-slate-500">
              No maintenance schedules defined yet. Click "New Maintenance Rule" to build your first rule-driven schedule.
            </div>
          ) : (
            schedules.map((sc) => (
              <div key={sc.id} className="card p-5">
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="flex items-center gap-2">
                      <CalendarClock className="h-4 w-4 text-mo-navy dark:text-teal-300" />
                      <h3 className="text-base font-semibold text-slate-900 dark:text-white">
                        {sc.name}
                      </h3>
                    </div>
                    {sc.description && (
                      <p className="mt-1 text-xs text-slate-500">{sc.description}</p>
                    )}
                  </div>
                  <span className="rounded-full bg-mo-navy/10 px-2.5 py-0.5 text-xs font-semibold text-mo-navy dark:bg-mo-gold/20 dark:text-teal-300">
                    {sc.trigger_type === "calendar"
                      ? `Every ${sc.interval_days} days`
                      : sc.trigger_type === "round_count"
                      ? `Every ${sc.interval_rounds} rds`
                      : sc.trigger_type.replace("_", " ")}
                  </span>
                </div>
                <p className="mt-3 rounded-lg bg-slate-50 p-2.5 text-xs text-slate-700 dark:bg-slate-800/50 dark:text-slate-300">
                  {sc.task_instructions}
                </p>
                <div className="mt-3 flex flex-wrap items-center justify-between gap-2 text-xs text-slate-500">
                  <span>Assigned to: <strong>{sc.assigned_user_name}</strong></span>
                  <span>
                    Matches: <strong>{sc.matching_asset_count}</strong> • Pending:{" "}
                    <strong>{sc.pending_task_count}</strong>
                  </span>
                </div>
              </div>
            ))
          )}
        </div>
      )}

      {/* NOTIFICATION INBOX TAB */}
      {tab === "inbox" && (
        <div className="space-y-3">
          <div className="flex justify-end">
            <button
              type="button"
              onClick={() =>
                sendDesktopNotification(
                  "Armory Tracker Alert Test",
                  "Windows 11 desktop notifications are active for maintenance, expiring transfers, and low ammo."
                )
              }
              className="btn-secondary btn-sm"
            >
              <Bell className="h-3.5 w-3.5" />
              Test Windows 11 Desktop Notification
            </button>
          </div>
          {notifications.length === 0 ? (
            <div className="card p-10 text-center text-xs text-slate-500">
              Your notification inbox is empty.
            </div>
          ) : (
            notifications.map((n) => (
              <div
                key={n.id}
                className={`card flex items-start justify-between gap-4 p-4 ${
                  n.read ? "opacity-65" : "border-l-4 border-l-mo-gold"
                }`}
              >
                <div>
                  <div className="flex items-center gap-2">
                    <span
                      className={`rounded px-2 py-0.5 text-xs font-semibold ${
                        n.severity === "critical"
                          ? "bg-red-100 text-red-800"
                          : n.severity === "warning"
                          ? "bg-amber-100 text-amber-900"
                          : "bg-slate-100 text-slate-800"
                      }`}
                    >
                      {n.severity} • {n.category.replace("_", " ")}
                    </span>
                    <span className="text-xs text-slate-400">{formatDateTime(n.created_at)}</span>
                  </div>
                  <div className="mt-1 text-sm font-semibold text-slate-900 dark:text-white">
                    {n.title}
                  </div>
                  <p className="mt-0.5 text-xs text-slate-600 dark:text-slate-300">{n.message}</p>
                </div>
                {!n.read && (
                  <button
                    type="button"
                    onClick={() => markNotificationRead(n.id)}
                    className="btn-secondary btn-sm shrink-0"
                  >
                    <CheckCheck className="h-3.5 w-3.5" />
                    Mark Read
                  </button>
                )}
              </div>
            ))
          )}
        </div>
      )}

      {/* Create Maintenance Schedule Modal */}
      <Modal
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        title="Create Rule-Based Maintenance Schedule"
        subtitle="Target any combination of sites, categories, barrel lengths, or calibers using the visual Rule Builder."
        size="xl"
      >
        <form onSubmit={handleCreateSchedule} className="space-y-4">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="field-label">Schedule Name *</label>
              <input
                type="text"
                required
                className="input-field"
                placeholder='e.g. Bore Clean & Headspace Check — Rifles > 9"'
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Assign Tasks To (Entra or Local Staff) *</label>
              <select
                required
                className="input-field"
                value={assignedUserId}
                onChange={(e) => setAssignedUserId(e.target.value)}
              >
                {users.map((u) => (
                  <option key={u.id} value={u.id}>
                    {u.first_name} {u.last_name} ({u.role} • {u.auth_source})
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <div>
              <label className="field-label">Trigger Type *</label>
              <select
                className="input-field"
                value={triggerType}
                onChange={(e) =>
                  setTriggerType(
                    e.target.value as
                      | "calendar"
                      | "round_count"
                      | "checkout_return"
                      | "one_time"
                  )
                }
              >
                <option value="calendar">Recurring Calendar Interval (Days)</option>
                <option value="round_count">Round-Count Threshold (Rounds Fired)</option>
                <option value="checkout_return">Every Return from Officer Check-Out</option>
                <option value="one_time">One-Time Due Date</option>
              </select>
            </div>

            {triggerType === "calendar" && (
              <div>
                <label className="field-label">Interval (Days)</label>
                <input
                  type="number"
                  min={1}
                  className="input-field"
                  value={intervalDays}
                  onChange={(e) => setIntervalDays(e.target.value)}
                />
              </div>
            )}

            {triggerType === "round_count" && (
              <div>
                <label className="field-label">Every N Rounds Fired</label>
                <input
                  type="number"
                  min={50}
                  className="input-field"
                  value={intervalRounds}
                  onChange={(e) => setIntervalRounds(e.target.value)}
                />
              </div>
            )}

            {triggerType === "one_time" && (
              <div>
                <label className="field-label">Due Date</label>
                <input
                  type="date"
                  className="input-field"
                  value={dueDate}
                  onChange={(e) => setDueDate(e.target.value)}
                />
              </div>
            )}

            <div>
              <label className="field-label">Short Description</label>
              <input
                type="text"
                className="input-field"
                placeholder="Quarterly preventive armorer service"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
              />
            </div>
          </div>

          <div>
            <label className="field-label">Step-by-Step Armorer Instructions *</label>
            <textarea
              required
              className="input-field min-h-[72px]"
              placeholder="Clean bore, inspect gas rings and extractor spring, verify zero retention, lubricate bolt carrier..."
              value={instructions}
              onChange={(e) => setInstructions(e.target.value)}
            />
          </div>

          <div>
            <label className="field-label">Which Assets Should Receive This Schedule?</label>
            <RuleBuilder
              value={filterAst}
              onChange={setFilterAst}
              sites={sites}
              calibers={calibers}
              manufacturers={manufacturers}
            />
          </div>

          <div className="flex justify-end gap-2 border-t border-slate-200 pt-4 dark:border-slate-800">
            <button type="button" className="btn-secondary" onClick={() => setCreateOpen(false)}>
              Cancel
            </button>
            <button type="submit" disabled={savingSchedule} className="btn-primary">
              {savingSchedule ? <Loader2 className="h-4 w-4 animate-spin" /> : <CheckCircle2 className="h-4 w-4" />}
              Save Maintenance Schedule
            </button>
          </div>
        </form>
      </Modal>

      {/* Complete Task Modal */}
      <Modal
        open={Boolean(completingTask)}
        onClose={() => setCompletingTask(null)}
        title={`Complete Maintenance Task — ${completingTask?.asset_tag ?? ""}`}
        subtitle={completingTask?.schedule_name}
        size="sm"
      >
        <form onSubmit={handleCompleteTask} className="space-y-4">
          <p className="rounded-lg bg-slate-50 p-3 text-xs text-slate-600 dark:bg-slate-800 dark:text-slate-300">
            {completingTask?.task_instructions}
          </p>
          <div>
            <label className="field-label">Completion Notes &amp; Findings *</label>
            <textarea
              required
              className="input-field min-h-[84px]"
              placeholder="Cleaned, inspected, headspace checked PASS, lubricated and returned to rack..."
              value={completionNotes}
              onChange={(e) => setCompletionNotes(e.target.value)}
            />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              className="btn-secondary"
              onClick={() => setCompletingTask(null)}
            >
              Cancel
            </button>
            <button type="submit" disabled={submittingTask} className="btn-primary">
              {submittingTask ? "Saving..." : "Mark Complete"}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
};
