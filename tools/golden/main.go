// Command golden writes what go-migration v1.5.0 produces to a folder, so that
// the tests of the Rust version can compare with it:
//
//	go run . ../../tests/golden/go
//
// The Rust tests build the same cases, by name, in tests/support/cases.rs,
// src/schema/grammar/tests.rs and tests/dry_run.rs. Add a case here and there
// together.
package main

import (
	"bytes"
	"encoding/json"
	"log"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/gopackx/go-migration/pkg/schema"
	"github.com/gopackx/go-migration/pkg/schema/grammars"
)

// result is what one grammar makes of one case.
type result struct {
	SQL   []string `json:"sql"`
	Error string   `json:"error,omitempty"`
}

// golden holds the results by case and database.
type golden map[string]map[string]result

var databases = map[string]schema.Grammar{
	"postgres": grammars.NewPostgresGrammar(),
	"mysql":    grammars.NewMySQLGrammar(),
	"sqlite":   grammars.NewSQLiteGrammar(),
}

func (g golden) add(name string, compile func(schema.Grammar) ([]string, error)) {
	if _, exists := g[name]; exists {
		log.Fatalf("two cases are called %q", name)
	}
	g[name] = map[string]result{}
	for database, grammar := range databases {
		sql, err := compile(grammar)
		r := result{SQL: sql}
		if err != nil {
			r.Error = err.Error()
		}
		if r.SQL == nil {
			r.SQL = []string{}
		}
		g[name][database] = r
	}
}

type define func(bp *schema.Blueprint)

func (g golden) create(name, table string, fn define) {
	g.add("create/"+name, func(grammar schema.Grammar) ([]string, error) {
		bp := schema.NewBlueprint(table)
		fn(bp)
		return grammar.CompileCreate(bp)
	})
}

func (g golden) alter(name, table string, fn define) {
	g.add("alter/"+name, func(grammar schema.Grammar) ([]string, error) {
		bp := schema.NewBlueprint(table)
		fn(bp)
		return grammar.CompileAlter(bp)
	})
}

// both adds a case for a new table and one for a table that exists.
func (g golden) both(name, createTable, alterTable string, fn define) {
	g.create(name, createTable, fn)
	g.alter(name, alterTable, fn)
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: golden <folder>")
	}
	write(filepath.Join(os.Args[1], "schema.json"), schemaCases())
	write(filepath.Join(os.Args[1], "queries.json"), queryCases())
	write(filepath.Join(os.Args[1], "names.json"), nameCases())
	write(filepath.Join(os.Args[1], "dry_run.json"), dryRunCases())
}

func write[T any](path string, cases map[string]T) {
	var out bytes.Buffer
	enc := json.NewEncoder(&out)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(cases); err != nil {
		log.Fatal(err)
	}
	if err := os.WriteFile(path, out.Bytes(), 0o644); err != nil {
		log.Fatal(err)
	}
	log.Printf("%s: %d cases", path, len(cases))
}

// The names that contain every quote character of the databases.
const (
	oddTable  = "odd\"tab`le's"
	oddColumn = "we\"ird col`'s"
	oddOther  = "an\"other`'s"
)

func schemaCases() golden {
	g := golden{}
	columnTypes(g)
	defaults(g)
	tables(g)
	indexes(g)
	foreignKeys(g)
	alters(g)
	return g
}

// columnTypes adds every column type with every modifier.
func columnTypes(g golden) {
	const uuid = "6f1ed002-ab5d-42b1-8f5e-0a1b2c3d4e5f"
	columns := []struct {
		name  string
		add   func(bp *schema.Blueprint) *schema.ColumnDefinition
		value any
		raw   string
	}{
		{"string", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.String("c", 100) }, "x", "'raw'"},
		{"string_without_length", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.String("c", 0) }, "x", "'raw'"},
		{"char", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Char("c", 10) }, "x", "'raw'"},
		{"char_without_length", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Char("c", 0) }, "x", "'raw'"},
		{"text", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Text("c") }, "x", "('raw')"},
		{"medium_text", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.MediumText("c") }, "x", "('raw')"},
		{"long_text", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.LongText("c") }, "x", "('raw')"},
		{"tiny_int", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.TinyInt("c") }, 1, "(1 + 1)"},
		{"small_int", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.SmallInt("c") }, 1, "(1 + 1)"},
		{"integer", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Integer("c") }, 1, "(1 + 1)"},
		{"big_integer", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.BigInteger("c") }, 1, "(1 + 1)"},
		{"decimal", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Decimal("c", 8, 2) }, 1.5, "(1 + 1)"},
		{"decimal_without_precision", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Decimal("c", 0, 0) }, 1.5, "(1 + 1)"},
		{"float", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Float("c") }, 1.5, "(1 + 1)"},
		{"boolean", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Boolean("c") }, true, "FALSE"},
		{"date", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Date("c") }, "2026-01-02", "('2026-01-02')"},
		{"timestamp", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Timestamp("c") }, "2026-01-02 03:04:05", "CURRENT_TIMESTAMP"},
		{"uuid", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.UUID("c") }, uuid, "'" + uuid + "'"},
		{"json", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.JSON("c") }, `{"a":1}`, "('{}')"},
		{"binary", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Binary("c") }, "x", "('raw')"},
		{"enum", func(bp *schema.Blueprint) *schema.ColumnDefinition { return bp.Enum("c", []string{"a", "it's"}) }, "a", "'a'"},
	}
	modifiers := []string{
		"plain",
		"nullable",
		"default",
		"default_raw",
		"primary",
		"unique",
		"unsigned",
		"auto_increment",
		"nullable+default",
		"nullable+unique",
		"nullable+default+unique",
		"auto_increment+primary",
		"unsigned+auto_increment+primary",
	}
	for _, column := range columns {
		for _, combination := range modifiers {
			g.both("column/"+column.name+"/"+combination, "items", "keyless", func(bp *schema.Blueprint) {
				col := column.add(bp)
				for _, modifier := range strings.Split(combination, "+") {
					switch modifier {
					case "nullable":
						col.Nullable()
					case "default":
						col.Default(column.value)
					case "default_raw":
						col.DefaultRaw(column.raw)
					case "primary":
						col.Primary()
					case "unique":
						col.Unique()
					case "unsigned":
						col.Unsigned()
					case "auto_increment":
						col.AutoIncrement()
					}
				}
			})
		}
	}
}

// defaults adds the values that Default accepts.
func defaults(g golden) {
	add := func(name string, fn define) { g.create("default/"+name, "items", fn) }

	texts := map[string]string{
		"empty":         "",
		"quotes":        "it's \"a\" `test`",
		"backslash":     `C:\temp\it's\`,
		"backslash_end": `\`,
		"unicode":       "héllo ✓",
	}
	for name, value := range texts {
		add("text/"+name, func(bp *schema.Blueprint) { bp.String("c", 50).Default(value) })
		add("long_text/"+name, func(bp *schema.Blueprint) { bp.Text("c").Default(value) })
	}
	numbers := map[string]any{
		"zero":             0,
		"negative":         -42,
		"int8":             int8(-128),
		"uint8":            uint8(255),
		"int16":            int16(-32768),
		"uint16":           uint16(65535),
		"int64_min":        int64(-1 << 63),
		"uint32":           uint32(1<<32 - 1),
		"uint64_max":       uint64(1<<64 - 1),
		"float":            0.1,
		"float32":          float32(0.1),
		"float_whole":      2.0,
		"float_zero":       0.0,
		"float_negative":   -1.25,
		"float_100000":     100000.0,
		"float_million":    1000000.0,
		"float_large":      123456789.5,
		"float32_large":    float32(16777216),
		"float_huge":       1e100,
		"float_small":      0.0001,
		"float_very_small": 0.00001234,
	}
	for name, value := range numbers {
		add("number/"+name, func(bp *schema.Blueprint) { bp.Float("c").Default(value) })
	}
	add("false", func(bp *schema.Blueprint) { bp.Boolean("c").Default(false) })
	add("null", func(bp *schema.Blueprint) { bp.String("c", 50).Nullable().Default((*string)(nil)) })
	add("empty_raw", func(bp *schema.Blueprint) { bp.String("c", 50).DefaultRaw("") })
	add("empty_raw_keeps_default", func(bp *schema.Blueprint) { bp.String("c", 50).Default("x").DefaultRaw("") })
	add("last_wins", func(bp *schema.Blueprint) { bp.Integer("c").Default(1).DefaultRaw("(1 + 1)").Default(3) })

	jakarta := time.FixedZone("WIB", 7*3600)
	newYork := time.FixedZone("EST", -5*3600)
	times := map[string]time.Time{
		"utc":          time.Date(2026, 1, 2, 3, 4, 5, 0, time.UTC),
		"fraction":     time.Date(2026, 1, 2, 3, 4, 5, 600_000_000, jakarta),
		"microseconds": time.Date(2026, 1, 2, 3, 4, 5, 123_456_789, newYork),
		"nanoseconds":  time.Date(2026, 1, 2, 3, 4, 5, 999, time.UTC),
	}
	for name, value := range times {
		add("time/timestamp/"+name, func(bp *schema.Blueprint) { bp.Timestamp("c").Default(value) })
		add("time/date/"+name, func(bp *schema.Blueprint) { bp.Date("c").Default(value) })
	}
}

// tables adds whole tables.
func tables(g golden) {
	g.create("table/no_columns", "items", func(bp *schema.Blueprint) {})
	g.create("table/only_an_index", "items", func(bp *schema.Blueprint) { bp.Index("c") })
	g.create("table/helpers", "items", func(bp *schema.Blueprint) {
		bp.ID()
		bp.Timestamps()
		bp.SoftDeletes()
	})
	g.create("table/users", "items", func(bp *schema.Blueprint) {
		bp.ID()
		bp.String("name", 255)
		bp.String("email", 255).Unique()
		bp.Boolean("active").Default(true)
		bp.Timestamps()
	})
	g.create("table/composite_primary", "items", func(bp *schema.Blueprint) {
		bp.BigInteger("a").Primary()
		bp.BigInteger("b").Primary()
		bp.String("name", 20)
	})
	g.create("table/everything", "items", func(bp *schema.Blueprint) {
		bp.ID()
		bp.BigInteger("parent_id").Unsigned().Nullable()
		bp.String("title", 200)
		bp.String("slug", 200)
		bp.Decimal("price", 10, 2).Unsigned().Default(0)
		bp.Enum("status", []string{"draft", "published"}).Default("draft")
		bp.JSON("meta").Nullable()
		bp.Timestamps()
		bp.SoftDeletes()
		bp.Index("status", "price")
		bp.UniqueIndex("slug")
		bp.Foreign("parent_id").References("id").On("parents").OnDeleteAction("SET NULL").OnUpdateAction("CASCADE")
	})
	g.create("table/odd_names", oddTable, func(bp *schema.Blueprint) {
		bp.ID()
		bp.String(oddColumn, 50).Unique()
		bp.Enum(oddOther, []string{`App\User`, "it's", `end\`}).Default(`end\`)
		bp.Index(oddColumn)
		bp.UniqueIndex(oddColumn, oddOther)
	})
	g.both("enum/without_values", "items", "keyless", func(bp *schema.Blueprint) { bp.Enum("c", nil) })
	g.both("enum/one_value", "items", "keyless", func(bp *schema.Blueprint) { bp.Enum("c", []string{"a"}) })
}

// indexes adds every kind of index, in a new table and in one that has the
// columns title and subtitle already.
func indexes(g golden) {
	kinds := []struct {
		name string
		add  func(bp *schema.Blueprint, columns ...string) *schema.IndexDefinition
	}{
		{"index", (*schema.Blueprint).Index},
		{"unique_index", (*schema.Blueprint).UniqueIndex},
		{"fulltext_index", (*schema.Blueprint).FulltextIndex},
		{"spatial_index", (*schema.Blueprint).SpatialIndex},
	}
	for _, kind := range kinds {
		cases := map[string]define{
			"one":        func(bp *schema.Blueprint) { kind.add(bp, "title") },
			"two":        func(bp *schema.Blueprint) { kind.add(bp, "title", "subtitle") },
			"named":      func(bp *schema.Blueprint) { kind.add(bp, "title").Named("my_index") },
			"empty_name": func(bp *schema.Blueprint) { kind.add(bp, "title").Named("") },
		}
		for name, fn := range cases {
			g.create(kind.name+"/"+name, "items", func(bp *schema.Blueprint) {
				bp.String("title", 100)
				bp.String("subtitle", 100).Nullable()
				fn(bp)
			})
			g.alter(kind.name+"/"+name, "items", fn)
		}
	}
	// The table "places" has the column that no column type can make.
	g.alter("spatial_index/spatial_column", "places", func(bp *schema.Blueprint) { bp.SpatialIndex("position") })
	g.create("several_indexes", "items", func(bp *schema.Blueprint) {
		bp.ID()
		bp.String("title", 100)
		bp.String("subtitle", 100)
		bp.Index("title")
		bp.UniqueIndex("subtitle")
		bp.Index("subtitle", "title")
	})
}

func foreignKeys(g golden) {
	parent := func(bp *schema.Blueprint) { bp.BigInteger("other_id").Unsigned().Nullable() }
	cases := map[string]define{
		"plain": func(bp *schema.Blueprint) { bp.Foreign("other_id").References("id").On("parents") },
		"on_delete": func(bp *schema.Blueprint) {
			bp.Foreign("other_id").References("id").On("parents").OnDeleteAction("CASCADE")
		},
		"on_update": func(bp *schema.Blueprint) {
			bp.Foreign("other_id").References("id").On("parents").OnUpdateAction("CASCADE")
		},
		"both_actions": func(bp *schema.Blueprint) {
			bp.Foreign("other_id").References("id").On("parents").OnDeleteAction("SET NULL").OnUpdateAction("RESTRICT")
		},
		"without_on":         func(bp *schema.Blueprint) { bp.Foreign("other_id").References("id") },
		"without_references": func(bp *schema.Blueprint) { bp.Foreign("other_id").On("parents") },
	}
	for name, fn := range cases {
		g.both("foreign/"+name, "items", "keyless", func(bp *schema.Blueprint) {
			parent(bp)
			fn(bp)
		})
	}
	g.create("foreign/to_itself", "items", func(bp *schema.Blueprint) {
		bp.ID()
		bp.BigInteger("other_id").Unsigned().Nullable()
		bp.Foreign("other_id").References("id").On("items")
	})
	g.create("foreign/to_a_unique_index_of_itself", "items", func(bp *schema.Blueprint) {
		bp.ID()
		bp.String("code", 20)
		bp.String("parent_code", 20).Nullable()
		bp.BigInteger("root_id").Unsigned().Nullable()
		bp.UniqueIndex("code")
		bp.Foreign("parent_code").References("code").On("items")
		bp.Foreign("root_id").References("id").On("items")
	})
	// These two references are to nothing unique, so the databases refuse them.
	g.create("foreign/to_part_of_a_unique_index", "items", func(bp *schema.Blueprint) {
		bp.String("title", 20)
		bp.String("code", 20)
		bp.String("parent_code", 20).Nullable()
		bp.UniqueIndex("title", "code")
		bp.Foreign("parent_code").References("code").On("items")
	})
	g.create("foreign/to_an_index_of_itself", "items", func(bp *schema.Blueprint) {
		bp.String("code", 20)
		bp.String("parent_code", 20).Nullable()
		bp.Index("code")
		bp.Foreign("parent_code").References("code").On("items")
	})
	g.alter("foreign/on_an_existing_column", "items", func(bp *schema.Blueprint) {
		bp.String("note", 20).Nullable()
		bp.Foreign("free_id").References("id").On("parents")
	})
	g.alter("foreign/two_on_one_column", "keyless", func(bp *schema.Blueprint) {
		bp.BigInteger("other_id").Unsigned().Nullable()
		bp.Foreign("other_id").References("id").On("parents")
		bp.Foreign("other_id").References("id").On("others").OnDeleteAction("CASCADE")
	})
}

// alters adds the commands of Alter. The tests make the table "items" first,
// with the columns, the index and the foreign key that are used here.
func alters(g golden) {
	g.alter("nothing", "items", func(bp *schema.Blueprint) {})
	g.alter("drop_column", "items", func(bp *schema.Blueprint) { bp.DropColumn("body") })
	g.alter("rename_column", "items", func(bp *schema.Blueprint) { bp.RenameColumn("body", "content") })
	g.alter("drop_index", "items", func(bp *schema.Blueprint) { bp.DropIndex("idx_items_code") })
	g.alter("drop_foreign", "items", func(bp *schema.Blueprint) { bp.DropForeign("fk_items_parent_id") })
	g.alter("drop_foreign_and_its_column", "items", func(bp *schema.Blueprint) {
		bp.DropForeign("fk_items_parent_id")
		bp.DropColumn("parent_id")
	})
	g.alter("everything", "items", func(bp *schema.Blueprint) {
		bp.String("phone", 20).Nullable()
		bp.RenameColumn("body", "content")
		bp.DropIndex("idx_items_code")
		bp.DropColumn("code")
		bp.Integer("score").Default(0)
		bp.Index("phone", "score")
		bp.UniqueIndex("title")
		bp.BigInteger("other_id").Unsigned().Nullable()
		bp.Foreign("other_id").References("id").On("parents")
	})
	g.alter("reuse_a_dropped_name", "items", func(bp *schema.Blueprint) {
		bp.DropColumn("body")
		bp.Integer("body").Nullable()
		bp.Text("extra").Nullable()
	})
	g.alter("reuse_a_renamed_name", "items", func(bp *schema.Blueprint) {
		bp.RenameColumn("body", "old_body")
		bp.Text("body").Nullable()
	})
	g.alter("add_then_rename", "items", func(bp *schema.Blueprint) {
		bp.Text("extra").Nullable()
		bp.RenameColumn("extra", "more")
	})
	g.alter("index_with_the_name_of_a_column", "items", func(bp *schema.Blueprint) {
		bp.DropIndex("idx_items_code")
		bp.Text("idx_items_code").Nullable()
	})
	g.alter("id", "keyless", func(bp *schema.Blueprint) { bp.ID() })
	g.alter("id_and_a_column", "keyless", func(bp *schema.Blueprint) {
		bp.String("extra", 10).Nullable()
		bp.ID()
	})
	g.alter("replace_the_primary_key", "swap", func(bp *schema.Blueprint) {
		bp.String("extra", 10).Nullable()
		bp.DropColumn("old_id")
		bp.ID()
	})
	g.alter("replace_by_a_composite_primary_key", "swap", func(bp *schema.Blueprint) {
		bp.DropColumn("old_id")
		bp.BigInteger("a").Primary()
		bp.BigInteger("b").Primary()
	})
	g.alter("unique_column_and_its_index", "items", func(bp *schema.Blueprint) {
		bp.String("slug", 100).Nullable().Unique()
		bp.UniqueIndex("slug")
	})
	g.alter("unique_column_and_another_index", "items", func(bp *schema.Blueprint) {
		bp.String("slug", 100).Nullable().Unique()
		bp.Index("title")
	})
	g.alter("odd_names", oddTable, func(bp *schema.Blueprint) {
		bp.String(oddOther, 50).Nullable().Unique()
		bp.RenameColumn(oddColumn, oddColumn+"2")
		bp.Index(oddOther)
	})
}

// queryCases adds the statements that do not need a Blueprint.
func queryCases() golden {
	g := golden{}
	one := func(name string, compile func(schema.Grammar) string) {
		g.add(name, func(grammar schema.Grammar) ([]string, error) {
			// Go returns "" when the database has no such statement.
			if sql := compile(grammar); sql != "" {
				return []string{sql}, nil
			}
			return nil, nil
		})
	}
	type viewGrammar interface {
		CompileListViews() string
		CompileDropView(view string) string
	}

	for label, name := range map[string]string{
		"plain":     "users",
		"dot":       "app.users",
		"odd":       oddTable,
		"backslash": `a\'b`,
	} {
		one("quote_identifier/"+label, func(g schema.Grammar) string { return g.QuoteIdentifier(name) })
		one("drop/"+label, func(g schema.Grammar) string { return g.CompileDrop(name) })
		one("drop_if_exists/"+label, func(g schema.Grammar) string { return g.CompileDropIfExists(name) })
		one("rename/"+label, func(g schema.Grammar) string { return g.CompileRename(name, name+"2") })
		one("has_table/"+label, func(g schema.Grammar) string { return g.CompileHasTable(name) })
		one("has_table_in/"+label, func(g schema.Grammar) string { return g.CompileHasTableIn(name, "migrations") })
		one("has_column/"+label, func(g schema.Grammar) string { return g.CompileHasColumn(name, name) })
		one("tracking_table/"+label, func(g schema.Grammar) string { return g.CompileTrackingTable(name) })
		one("drop_view/"+label, func(g schema.Grammar) string {
			if views, ok := g.(viewGrammar); ok {
				return views.CompileDropView(name)
			}
			return ""
		})
	}
	for label, name := range map[string]string{
		"three_parts": "db.app.migrations",
		"empty_parts": ".app..migrations.",
		"only_dots":   "..",
	} {
		one("tracking_table/"+label, func(g schema.Grammar) string { return g.CompileTrackingTable(name) })
	}
	one("list_tables", schema.Grammar.CompileListTables)
	one("list_views", func(g schema.Grammar) string {
		if views, ok := g.(viewGrammar); ok {
			return views.CompileListViews()
		}
		return ""
	})
	g.add("drop_all_tables/two", func(g schema.Grammar) ([]string, error) {
		return g.CompileDropAllTables([]string{"users", oddTable}), nil
	})
	g.add("drop_all_tables/none", func(g schema.Grammar) ([]string, error) {
		return g.CompileDropAllTables(nil), nil
	})
	one("placeholder/1", func(g schema.Grammar) string { return g.Placeholder(1) })
	one("placeholder/12", func(g schema.Grammar) string { return g.Placeholder(12) })
	one("try_lock", func(g schema.Grammar) string { return g.CompileTryLock("key") })
	one("unlock", func(g schema.Grammar) string { return g.CompileUnlock("key") })
	return g
}
