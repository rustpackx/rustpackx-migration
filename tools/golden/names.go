package main

import (
	"errors"
	"log"

	"github.com/gopackx/go-migration/pkg/migrator"
	"github.com/gopackx/go-migration/pkg/schema"
)

type nothing struct{}

func (nothing) Up(*schema.Builder) error   { return nil }
func (nothing) Down(*schema.Builder) error { return nil }

// nameCases sorts names of migrations into those that Register refuses and
// those that it accepts, in the order in which they run.
func nameCases() map[string][]string {
	names := []string{
		// Both forms, in one year and in one second.
		"2026_01_01_000000_0001_b_second",
		"20260301000000_a_first",
		"2026_04_01_000000_0001_c_third",
		"20251231235959_z",
		"2026_01_01_000000_0002_a",
		"20260101000001_a",
		"2026_02_28_000000_9999_z",
		"20260301000000_b",
		"20260301000000_a",
		"20260301000000_a1",
		"20260301000000_a_",
		"20260301000000_a__b",
		"2026_03_01_000000_0000_a",
		// The digits do not have to be a date.
		"99999999999999_x",
		"0000_00_00_000000_0000_x",
		"20240215120000_create_users_table2",

		"",
		"create_users",
		"2024021512_create_users",
		"202402151200001_create_users",
		"20240215120000",
		"20240215120000_",
		"20240215120000__create",
		"20240215120000_Create_users",
		"20240215120000_createUsers",
		"20240215120000_1create",
		"20240215120000_create-users",
		"20240215120000_create users",
		"20240215120000_create_users\n",
		"20240215120000_créer",
		"20240215120000create",
		" 20240215120000_create",
		"m20240215120000_create",
		"٢٠٢٤٠٢١٥١٢٠٠٠٠_create",
		"2024_02_15_120405_create",
		"2024_02_15_120405_48270_create",
		"2024_02_15_120405_4827",
		"2024_02_15_120405_4827_",
		"2024_2_15_120405_4827_create",
		"2024-02-15-120405-4827_create",
		"2024_02_15_120405_4827_Create",
		"20240215_120000_create",
	}
	result := map[string][]string{"invalid": {}, "ordered": {}}
	registry := migrator.NewRegistry()
	for _, name := range names {
		err := registry.Register(name, nothing{})
		if errors.Is(err, migrator.ErrInvalidMigrationName) {
			result["invalid"] = append(result["invalid"], name)
		} else if err != nil {
			log.Fatal(err)
		}
	}
	for _, m := range registry.GetAll() {
		result["ordered"] = append(result["ordered"], m.Name)
	}
	return result
}
