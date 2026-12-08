import { describe, expect, it } from "vitest";
import { groupPackages, packageName } from "./packages";

describe("packages", () => {
  it("names a package after the archive, without its volume", () => {
    expect(packageName("curso.part1.rar")).toBe("curso");
    expect(packageName("curso.part12.rar")).toBe("curso");
    expect(packageName("filme.7z.001")).toBe("filme");
    expect(packageName("filme.r00")).toBe("filme");
    expect(packageName("fotos.zip")).toBe("fotos");
    expect(packageName("backup.tar.gz")).toBe("backup");
    expect(packageName("Aula 3.mp4")).toBe("Aula 3");
    expect(packageName("")).toBe("Pacote");
  });

  it("groups the parts of one archive together", () => {
    const files = ["curso.part1.rar", "x.pdf", "curso.part2.rar", "Curso.part3.rar", "filme.7z.001", "filme.7z.002"];
    const p = groupPackages(files, (f) => f);
    expect(p.map((x) => [x.name, x.entries.length])).toEqual([
      ["curso", 3],
      ["x", 1],
      ["filme", 2],
    ]);
  });
});
