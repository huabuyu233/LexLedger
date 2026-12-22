export type Batch = [string, string][]
export interface Store {
  read(): Promise<[number, Batch]>
  commit(revision: number, batch: Batch): Promise<number>
}
