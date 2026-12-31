# GeoNames city data

`cities.tsv.gz` is the city list from Photo Sorter for Android at commit
`0129bd439b25c3ce98b8ef4df23c6d991d7ebbf2`, originally derived from GeoNames
cities with a population of at least 1,000. It contains country, city, latitude,
and longitude, one row per line, gzip-compressed.

Source: https://www.geonames.org/ (country, city, coordinates only)
License: Creative Commons Attribution 4.0 International
https://creativecommons.org/licenses/by/4.0/

Modification: the original GeoNames fields were reduced to the four columns
used by sift; no city names or coordinates were changed.

Attribution: GeoNames, https://www.geonames.org/. This data is CC BY 4.0 and
is not covered by the sift Apache-2.0 license.
