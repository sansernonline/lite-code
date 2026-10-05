/** SRS §6 Workspace · table `workspaces` (workspace.sql). */
export interface Workspace {
  id: string;
  name: string;
  rootPath: string | null;
  localOnly: boolean;
  projectMemoryEnabled: boolean;
  isVcsRepo: boolean;
  lastOpenedAt: number | null;
  createdAt: number;
  updatedAt: number;
  revision: number;
}
