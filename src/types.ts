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
  totalCostUsd?: number | null;
  hasUnknownModelCost?: boolean;
  sourcePath: string;
};

export type ModelCost = {
  model: string;
  costUsd: number;
  inputTokens: number;
  outputTokens: number;
  thinkingTokens: number;
  cacheReadTokens: number;
  cacheCreationTokens: number;
  cacheCreation5mTokens: number;
  cacheCreation1hTokens: number;
  webSearchRequests: number;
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
  modelCosts: ModelCost[];
  systemPrompts: SessionEvent[];
  userPrompts: SessionEvent[];
  skills: SessionEvent[];
  subagents: SessionEvent[];
  compactions: SessionEvent[];
  tools: SessionEvent[];
  assistantMessages: SessionEvent[];
};

export type PathsInfo = {
  claudeProjectsDir: string;
  heimdallDataDir: string;
  databasePath: string;
};
