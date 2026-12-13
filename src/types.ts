export type SessionSummary = {
  id: string;
  projectSlug: string;
  cwd?: string | null;
  title: string;
  model?: string | null;
  gitBranch?: string | null;
  startedAt?: string | null;
  endedAt?: string | null;
  isLive: boolean;
  userPromptCount: number;
  skillCount: number;
  subagentCount: number;
  compactionCount: number;
  totalInputTokens: number;
  totalOutputTokens: number;
  totalCacheReadTokens: number;
  totalCacheCreationTokens: number;
  sourcePath: string;
};

export type SessionEvent = {
  id: number;
  sessionId: string;
  eventType: string;
  timestamp?: string | null;
  summary: string;
  detailJson: string;
};

export type TokenPoint = {
  timestamp?: string | null;
  messageId: string;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheCreationTokens: number;
  contextTokens: number;
  cumulativeOutput: number;
};

export type SessionDetail = {
  session: SessionSummary;
  events: SessionEvent[];
  tokenSeries: TokenPoint[];
  systemPrompts: SessionEvent[];
  userPrompts: SessionEvent[];
  skills: SessionEvent[];
  subagents: SessionEvent[];
  compactions: SessionEvent[];
  tools: SessionEvent[];
};

export type PathsInfo = {
  claudeProjectsDir: string;
  heimdallDataDir: string;
  databasePath: string;
};
